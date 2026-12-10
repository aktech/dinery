use dine_guest::ports::listening_ports;

const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F40 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 1 1 0000000000000000 100 0 0 10 0
   1: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 2 1 0000000000000000 100 0 0 10 0
   2: 0100007F:1F40 0100007F:D2F0 01 00000000:00000000 00:00000000 00000000  1001        0 3 1 0000000000000000 100 0 0 10 0
";
const TCP6: &str =
    "  sl  local_address                         remote_address                        st
   0: 00000000000000000000000000000000:0BB8 00000000000000000000000000000000:0000 0A 0
   1: 00000000000000000000000001000000:1389 00000000000000000000000000000000:0000 0A 0
";

#[test]
fn lists_each_listening_port_once_sorted() {
    assert_eq!(listening_ports(&[TCP, TCP6]), vec![3000, 5001, 8000]);
}

#[test]
fn established_connections_are_not_ports() {
    let only_established = "hdr\n   0: 0100007F:1F41 0100007F:D2F0 01 0\n";
    assert!(listening_ports(&[only_established]).is_empty());
}

#[test]
fn hostile_input_is_ignored_not_fatal() {
    let junk = "hdr\n\n   0:\n   1: zz:zz 0 0A\n   2: 0100007F:FFFFFF 0 0A\n   3: 0100007F:0000 0 0A\n\u{0}\u{ff}garbage";
    assert!(listening_ports(&[junk]).is_empty());
}

mod survey {
    use dine_guest::ports::{MAX_PORTS, REPROBE_SECS, Seen, survey};
    use dine_proto::ports::{PortInfo, PortKind};
    use std::sync::Mutex;

    /// A probe that answers with the current title and records each port asked.
    struct Probe {
        title: Mutex<String>,
        asked: Mutex<Vec<u16>>,
    }

    impl Probe {
        fn new(title: &str) -> Probe {
            Probe {
                title: Mutex::new(title.into()),
                asked: Mutex::default(),
            }
        }
        fn run(&self, seen: &mut Seen, listening: &[u16], now: u64) -> Vec<PortInfo> {
            survey(seen, listening, now, |port| {
                self.asked.lock().unwrap().push(port);
                PortInfo {
                    port,
                    title: Some(self.title.lock().unwrap().clone()),
                    kind: PortKind::Http,
                }
            })
        }
        fn asked(&self) -> Vec<u16> {
            let mut a = std::mem::take(&mut *self.asked.lock().unwrap());
            a.sort();
            a
        }
        fn retitle(&self, t: &str) {
            *self.title.lock().unwrap() = t.into();
        }
    }

    fn titles(infos: &[PortInfo]) -> Vec<(u16, Option<&str>)> {
        infos.iter().map(|i| (i.port, i.title.as_deref())).collect()
    }

    #[test]
    fn a_new_port_is_probed_at_once_and_then_not_for_a_while() {
        let p = Probe::new("Booting");
        let mut seen = Seen::default();
        let out = p.run(&mut seen, &[3000, 8000], 100);
        assert_eq!(
            titles(&out),
            vec![(3000, Some("Booting")), (8000, Some("Booting"))]
        );
        assert_eq!(p.asked(), vec![3000, 8000]);
        p.retitle("Shop");
        let out = p.run(&mut seen, &[3000, 8000], 100 + REPROBE_SECS - 1);
        assert!(p.asked().is_empty());
        assert_eq!(titles(&out)[1], (8000, Some("Booting")));
    }

    #[test]
    fn an_open_port_is_probed_again_every_interval_so_a_late_title_shows() {
        let p = Probe::new("Booting");
        let mut seen = Seen::default();
        p.run(&mut seen, &[8000], 100);
        p.asked();
        p.retitle("Shop");
        let out = p.run(&mut seen, &[8000], 100 + REPROBE_SECS);
        assert_eq!(p.asked(), vec![8000]);
        assert_eq!(titles(&out), vec![(8000, Some("Shop"))]);
    }

    #[test]
    fn a_port_that_closes_and_reopens_is_probed_again_at_once() {
        let p = Probe::new("Old");
        let mut seen = Seen::default();
        p.run(&mut seen, &[8000], 100);
        assert!(p.run(&mut seen, &[], 101).is_empty());
        p.asked();
        p.retitle("New");
        let out = p.run(&mut seen, &[8000], 102);
        assert_eq!(p.asked(), vec![8000]);
        assert_eq!(titles(&out), vec![(8000, Some("New"))]);
    }

    #[test]
    fn a_clock_that_went_back_does_not_freeze_a_title() {
        let p = Probe::new("x");
        let mut seen = Seen::default();
        p.run(&mut seen, &[8000], 1_000);
        p.asked();
        p.run(&mut seen, &[8000], 10);
        assert_eq!(p.asked(), vec![8000]);
    }

    #[test]
    fn at_most_a_bounded_number_of_ports_are_probed_and_listed() {
        let p = Probe::new("x");
        let mut seen = Seen::default();
        let many: Vec<u16> = (1000..1200).collect();
        let out = p.run(&mut seen, &many, 1);
        assert_eq!(out.len(), MAX_PORTS);
        assert_eq!(p.asked().len(), MAX_PORTS);
        assert!(seen.len() <= MAX_PORTS);
    }
}

mod probe {
    use dine_guest::ports::{READ_CAP, probe};
    use dine_proto::ports::{PortInfo, PortKind};
    use std::cell::RefCell;
    use std::io::{self, Read, Write};
    use std::rc::Rc;

    /// A server's side of one connection: canned bytes, then EOF or an error.
    struct Fake {
        reply: Box<dyn Read>,
        end: Option<io::ErrorKind>,
        sent: Rc<RefCell<Vec<u8>>>,
        read: Rc<RefCell<usize>>,
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let len = buf.len().min(4096);
            let n = self.reply.read(&mut buf[..len])?;
            *self.read.borrow_mut() += n;
            match (n, self.end) {
                (0, Some(kind)) => Err(kind.into()),
                _ => Ok(n),
            }
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.sent.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Serves `replies` one connection each and records what was sent and
    /// how much was read.
    struct Server {
        replies: Vec<(Box<dyn Read>, Option<io::ErrorKind>)>,
        sent: Vec<Rc<RefCell<Vec<u8>>>>,
        read: Rc<RefCell<usize>>,
    }

    impl Server {
        fn new() -> Server {
            Server {
                replies: vec![],
                sent: vec![],
                read: Rc::default(),
            }
        }
        fn then(mut self, reply: &str) -> Server {
            self.replies
                .push((Box::new(io::Cursor::new(reply.as_bytes().to_vec())), None));
            self
        }
        fn then_stall(mut self, reply: &str) -> Server {
            self.replies.push((
                Box::new(io::Cursor::new(reply.as_bytes().to_vec())),
                Some(io::ErrorKind::TimedOut),
            ));
            self
        }
        fn then_endless(mut self, head: &str) -> Server {
            let r = io::Cursor::new(head.as_bytes().to_vec()).chain(io::repeat(b'a'));
            self.replies.push((Box::new(r), None));
            self
        }
        fn probe(&mut self, port: u16) -> PortInfo {
            self.replies.reverse();
            probe(port, || {
                let (reply, end) = self
                    .replies
                    .pop()
                    .ok_or_else(|| io::Error::from(io::ErrorKind::ConnectionRefused))?;
                let sent = Rc::new(RefCell::new(vec![]));
                self.sent.push(sent.clone());
                Ok(Fake {
                    reply,
                    end,
                    sent,
                    read: self.read.clone(),
                })
            })
        }
        fn requests(&self) -> Vec<String> {
            self.sent
                .iter()
                .map(|s| String::from_utf8_lossy(&s.borrow()).into_owned())
                .collect()
        }
    }

    fn http(title: Option<&str>) -> (Option<String>, PortKind) {
        (title.map(str::to_owned), PortKind::Http)
    }

    fn got(p: PortInfo) -> (Option<String>, PortKind) {
        (p.title, p.kind)
    }

    const PAGE: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n<html><head><title>Checkout preview</title></head></html>";

    #[test]
    fn a_web_page_gives_its_title_from_a_plain_get_of_the_root() {
        let mut s = Server::new().then(PAGE);
        let p = s.probe(8000);
        assert_eq!(p.port, 8000);
        assert_eq!(got(p), http(Some("Checkout preview")));
        let req = &s.requests()[0];
        assert!(req.starts_with("GET / HTTP/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nHost: localhost:8000\r\n"), "{req}");
        assert!(req.contains("\r\nConnection: close\r\n"), "{req}");
        assert!(req.ends_with("\r\n\r\n"), "{req}");
    }

    #[test]
    fn a_server_that_keeps_the_connection_open_still_gives_its_title() {
        let mut s = Server::new().then_stall(PAGE);
        assert_eq!(got(s.probe(8000)), http(Some("Checkout preview")));
    }

    #[test]
    fn an_http_answer_without_a_title_is_http_with_no_title() {
        let mut s = Server::new()
            .then("HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}");
        assert_eq!(got(s.probe(3000)), http(None));
    }

    #[test]
    fn a_chunked_body_is_joined_before_the_title_is_read() {
        let mut s = Server::new().then(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n9\r\n<title>Ch\r\n11\r\neckout preview</t\r\n6\r\nitle>\n\r\n0\r\n\r\n",
        );
        assert_eq!(got(s.probe(8000)), http(Some("Checkout preview")));
    }

    #[test]
    fn an_absurd_chunk_size_is_not_trusted() {
        let mut s = Server::new().then(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n<title>Big</title>\r\n",
        );
        assert_eq!(got(s.probe(8000)), http(Some("Big")));
    }

    #[test]
    fn a_banner_or_an_echo_is_not_http() {
        let mut ssh = Server::new().then("SSH-2.0-OpenSSH_9.6\r\n");
        assert_eq!(got(ssh.probe(22)), (None, PortKind::Other));
        let mut echo = Server::new().then("GET / HTTP/1.1\r\nHost: localhost:7000\r\n\r\n");
        assert_eq!(got(echo.probe(7000)), (None, PortKind::Other));
    }

    #[test]
    fn silence_a_refusal_or_garbage_is_not_http() {
        let mut silent = Server::new().then_stall("");
        assert_eq!(got(silent.probe(7000)), (None, PortKind::Other));
        let mut refused = Server::new();
        assert_eq!(got(refused.probe(7000)), (None, PortKind::Other));
        let mut junk = Server::new().then("\u{0}\u{ff}HTTP/1.1 200 OK\r\n\r\n<title>x</title>");
        assert_eq!(got(junk.probe(7000)), (None, PortKind::Other));
    }

    #[test]
    fn a_huge_page_is_read_no_further_than_the_cap() {
        let mut s = Server::new().then_endless("HTTP/1.1 200 OK\r\n\r\n<html>");
        assert_eq!(got(s.probe(8000)), http(None));
        assert!(*s.read.borrow() <= READ_CAP, "read {}", s.read.borrow());
        let mut endless_head = Server::new().then_endless("HTTP/1.1 200 OK\r\nX-Pad: ");
        assert_eq!(got(endless_head.probe(8000)), http(None));
    }

    #[test]
    fn a_redirect_on_the_same_server_is_followed() {
        let mut s = Server::new()
            .then("HTTP/1.1 302 Found\r\nLocation: /login?next=%2F\r\n\r\n")
            .then("HTTP/1.1 301 Moved\r\nlocation: http://localhost:8000/login/\r\n\r\n")
            .then(PAGE);
        assert_eq!(got(s.probe(8000)), http(Some("Checkout preview")));
        let reqs = s.requests();
        assert!(
            reqs[1].starts_with("GET /login?next=%2F HTTP/1.1\r\n"),
            "{}",
            reqs[1]
        );
        assert!(
            reqs[2].starts_with("GET /login/ HTTP/1.1\r\n"),
            "{}",
            reqs[2]
        );
    }

    #[test]
    fn a_redirect_anywhere_else_is_never_followed() {
        for to in [
            "http://example.com/",
            "//example.com/x",
            "https://localhost:8000/",
            "http://localhost:9000/",
            "http://127.0.0.1.example.com:8000/",
            "http://user@evil.example:8000/",
            "/a b HTTP/1.0",
            "/a\u{7f}",
        ] {
            let mut s = Server::new()
                .then(&format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n\r\n"))
                .then(PAGE);
            assert_eq!(got(s.probe(8000)), http(None), "{to}");
            assert_eq!(s.requests().len(), 1, "followed {to}");
        }
    }

    #[test]
    fn redirects_stop_after_a_few_hops() {
        let hop = "HTTP/1.1 302 Found\r\nLocation: /again\r\n\r\n";
        let mut s = Server::new();
        for _ in 0..10 {
            s = s.then(hop);
        }
        assert_eq!(got(s.probe(8000)), http(None));
        assert!(s.requests().len() <= 4, "{} requests", s.requests().len());
    }
}

mod title {
    use dine_guest::ports::page_title;

    #[test]
    fn reads_the_title_from_the_head() {
        let html = "<!doctype html><html><head><meta charset=utf-8>\n<TITLE data-x=1>\n  Checkout\n  preview </TITLE></head><body><title>not this</title>";
        assert_eq!(page_title(html).as_deref(), Some("Checkout preview"));
    }

    #[test]
    fn decodes_common_entities() {
        let html = "<title>Tom &amp; Jerry&#39;s &lt;shop&gt; &quot;new&quot;&nbsp;&mdash; &#x263A; &copy;</title>";
        assert_eq!(
            page_title(html).as_deref(),
            Some("Tom & Jerry's <shop> \"new\" \u{2014} \u{263a} \u{a9}")
        );
    }

    #[test]
    fn unknown_or_broken_entities_stay_as_written() {
        let html = "<title>a &bogus; b &#xZZ; c &#1114112; d &amp</title>";
        assert_eq!(
            page_title(html).as_deref(),
            Some("a &bogus; b &#xZZ; c &#1114112; d &amp")
        );
    }

    #[test]
    fn tags_inside_the_title_are_dropped() {
        let html = "<title>Hello <b>big <i>world</i></b></title>";
        assert_eq!(page_title(html).as_deref(), Some("Hello big world"));
    }

    #[test]
    fn a_title_in_a_comment_or_a_longer_tag_name_is_not_the_title() {
        let html = "<!-- <title>old</title> --><titlebar>x</titlebar><title>real</title>";
        assert_eq!(page_title(html).as_deref(), Some("real"));
    }

    #[test]
    fn a_page_without_a_title_or_with_an_empty_one_has_none() {
        assert_eq!(page_title("<html><body>hi</body></html>"), None);
        assert_eq!(page_title("<title>  </title>"), None);
    }

    #[test]
    fn an_unclosed_title_is_malformed_and_has_none() {
        assert_eq!(page_title("<title>never closed"), None);
        assert_eq!(page_title("<title"), None);
        assert_eq!(page_title("<!-- <title>x</title>"), None);
    }

    #[test]
    fn control_characters_and_length_are_cleaned() {
        let long = format!("<title>a\u{1b}[2Jb{}</title>", "x".repeat(10_000));
        let t = page_title(&long).unwrap();
        assert!(t.starts_with("a[2Jb"), "{t}");
        assert_eq!(t.chars().count(), dine_proto::ports::MAX_TITLE_CHARS);
    }

    #[test]
    fn an_encoded_control_character_is_cleaned_too() {
        assert_eq!(
            page_title("<title>a&#27;b&#x202E;c</title>").as_deref(),
            Some("abc")
        );
    }
}

#[test]
fn dines_own_service_ports_are_not_listed() {
    // 127.0.0.1:7480, where `dine-guest services` serves a cluster's API.
    let t = "hdr\n   0: 0100007F:1D38 00000000:0000 0A 0\n   1: 0100007F:1F40 00000000:0000 0A 0\n";
    assert_eq!(listening_ports(&[t]), vec![8000]);
}

/// The ports the services keeper holds for dined (a credential plug-in's
/// 6379, say) are dine's, like 7480 to 7489: never listed, never probed.
#[test]
fn the_ports_the_services_keeper_holds_are_not_listed() {
    let held = dine_guest::services::held_ports("6379 7484 443=8443 junk");
    // `port=at`: the keeper listens on `at` for dined's `port`.
    assert_eq!(held, vec![6379, 7484, 443, 8443]);
    let tcp =
        "hdr\n   0: 0100007F:18EB 00000000:0000 0A 0\n   1: 0100007F:0BB8 00000000:0000 0A 0\n";
    assert_eq!(
        dine_guest::ports::listening_ports_except(&[tcp], &held),
        vec![3000]
    );
}
