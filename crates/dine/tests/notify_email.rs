//! The emails dined sends: subject, deep link, turn-off link, plain text
//! and HTML, and nothing a header or a page could be tricked with.

use data_encoding::BASE64;
use dine::notify::email::{Envelope, compose, scrub};
use dine_proto::notify::{EventKind, Notice};

fn notice(id: &str, kind: EventKind, title: &str) -> Notice {
    Notice {
        id: id.into(),
        kind,
        at_ms: 1_790_000_000_000,
        machine: "lab".into(),
        title: title.into(),
        text: "Claude asks to run npm install.".into(),
        link: "/a/m-1/abcdefgh".into(),
        untrusted: false,
    }
}

fn env() -> Envelope<'static> {
    Envelope {
        from: "dine@example.com",
        to: "alice@example.com",
        app_url: "https://dine.example.com/",
        date: jiff::Timestamp::from_second(1_790_000_000).unwrap(),
        subject: None,
    }
}

/// The message's headers (unfolded) and its decoded text and HTML parts.
struct Parsed {
    headers: Vec<(String, String)>,
    text: String,
    html: String,
}

fn parse(raw: &[u8]) -> Parsed {
    let raw = std::str::from_utf8(raw).expect("7-bit message");
    assert!(
        !raw.contains('\n') || raw.split('\n').all(|l| l.is_empty() || l.ends_with('\r')),
        "CRLF only"
    );
    let (head, body) = raw.split_once("\r\n\r\n").unwrap();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in head.split("\r\n") {
        if line.starts_with([' ', '\t']) {
            headers.last_mut().unwrap().1.push_str(line.trim_start());
        } else {
            let (k, v) = line.split_once(": ").unwrap();
            headers.push((k.into(), v.into()));
        }
    }
    let part = |ty: &str| {
        let at = body
            .find(&format!("Content-Type: {ty}"))
            .unwrap_or_else(|| panic!("no {ty} part"));
        let rest = &body[at..];
        let start = rest.find("\r\n\r\n").unwrap() + 4;
        let end = rest[start..].find("\r\n--").unwrap() + start;
        let b64: String = rest[start..end].split("\r\n").collect();
        String::from_utf8(BASE64.decode(b64.as_bytes()).unwrap()).unwrap()
    };
    Parsed {
        text: part("text/plain"),
        html: part("text/html"),
        headers,
    }
}

impl Parsed {
    fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(h, _)| h.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

#[test]
fn one_notice_says_what_happened_links_to_the_agent_and_offers_a_turn_off_link() {
    let n = notice("n1", EventKind::NeedsInput, "fix-login");
    let m = parse(&compose(&[n], &env()));
    assert_eq!(
        m.header("Subject"),
        Some("[dine] fix-login needs your input")
    );
    assert_eq!(m.header("To"), Some("alice@example.com"));
    assert_eq!(m.header("From"), Some("dine <dine@example.com>"));
    let link = "https://dine.example.com/a/m-1/abcdefgh";
    let off = "https://dine.example.com/settings/notifications?off=needs_input";
    for body in [&m.text, &m.html] {
        assert!(body.contains(link), "{body}");
        assert!(body.contains(off), "{body}");
        assert!(body.contains("Claude asks to run npm install."));
    }
    assert!(
        m.text.contains("Agent needs input"),
        "names what the link turns off"
    );
    assert_eq!(m.header("List-Unsubscribe"), Some(&*format!("<{off}>")));
}

#[test]
fn a_bare_agents_message_says_its_text_is_untrusted_and_others_do_not() {
    let mut n = notice("n1", EventKind::Message, "red-team");
    n.untrusted = true;
    let m = parse(&compose(&[n.clone()], &env()));
    for body in [&m.text, &m.html] {
        assert!(body.contains(dine::notify::email::UNTRUSTED), "{body}");
    }
    n.untrusted = false;
    let m = parse(&compose(&[n], &env()));
    assert!(!m.text.contains(dine::notify::email::UNTRUSTED));
}

#[test]
fn the_same_notice_always_has_the_same_message_id_so_a_resend_is_recognised() {
    let a = parse(&compose(
        &[notice("n1", EventKind::NeedsInput, "x")],
        &env(),
    ));
    let b = parse(&compose(
        &[notice("n1", EventKind::NeedsInput, "x")],
        &env(),
    ));
    let c = parse(&compose(
        &[notice("n2", EventKind::NeedsInput, "x")],
        &env(),
    ));
    assert_eq!(a.header("Message-ID"), b.header("Message-ID"));
    assert_ne!(a.header("Message-ID"), c.header("Message-ID"));
    assert!(a.header("Message-ID").unwrap().starts_with('<'));
}

#[test]
fn a_digest_lists_every_notice_with_its_link_and_one_turn_off_link_per_kind() {
    let ns = vec![
        notice("a", EventKind::NeedsInput, "api"),
        notice("b", EventKind::NeedsInput, "web"),
        notice("c", EventKind::RunFailed, "nightly"),
    ];
    let m = parse(&compose(&ns, &env()));
    assert_eq!(
        m.header("Subject"),
        Some("[dine] 3 updates: api needs your input, and 2 more")
    );
    for t in [
        "api needs your input",
        "web needs your input",
        "nightly failed",
    ] {
        assert!(m.text.contains(t) && m.html.contains(t), "{t}");
    }
    assert_eq!(m.text.matches("off=needs_input").count(), 1);
    assert_eq!(m.text.matches("off=run_failed").count(), 1);
}

#[test]
fn a_title_cannot_add_headers_and_non_ascii_is_encoded() {
    let m = parse(&compose(
        &[notice(
            "n",
            EventKind::Finished,
            "x\r\nBcc: mallory@example.net",
        )],
        &env(),
    ));
    assert!(m.header("Bcc").is_none());
    assert!(!m.headers.iter().any(|(_, v)| v.contains('\n')));
    let raw = compose(&[notice("n", EventKind::Finished, "café")], &env());
    let p = parse(&raw);
    let s = p.header("Subject").unwrap();
    assert!(s.starts_with("=?UTF-8?B?"), "{s}");
    assert!(p.text.contains("café finished"));
}

#[test]
fn html_shows_titles_as_text_never_markup() {
    let m = parse(&compose(
        &[notice(
            "n",
            EventKind::Finished,
            "<script>alert(1)</script>",
        )],
        &env(),
    ));
    assert!(!m.html.contains("<script>"));
    assert!(m.html.contains("&lt;script&gt;"));
}

#[test]
fn scrub_hides_tokens_and_keeps_only_a_short_preview() {
    let s = scrub("Pushed with ghp_0123456789abcdefghijABCDEFGHIJ012345 and done");
    assert!(!s.contains("ghp_0123456789"), "{s}");
    assert!(s.contains("Pushed with") && s.contains("and done"));
    let s = scrub("key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAA in the log");
    assert!(!s.contains("sk-ant"), "{s}");
    let long: String = (0..100).map(|i| format!("line {i}\n")).collect();
    let s = scrub(&long);
    assert!(s.lines().count() <= 6, "{s}");
    assert!(s.contains("line 99"), "keeps the end, where the result is");
    assert!(s.len() <= 400);
}

#[test]
fn an_agents_message_is_titled_as_the_agent_chose_and_keeps_its_whole_text() {
    let mut n = notice("message:w1:1", EventKind::Message, "Nightly digest");
    n.text = (1..=12)
        .map(|i| format!("{i}. thing to look at"))
        .collect::<Vec<_>>()
        .join("\n");
    let m = parse(&compose(&[n], &env()));
    assert_eq!(m.header("Subject"), Some("[dine] Nightly digest"));
    assert!(m.text.contains("1. thing to look at"), "{}", m.text);
    assert!(m.text.contains("12. thing to look at"), "{}", m.text);
    assert!(m.html.contains("12. thing to look at"));
}
