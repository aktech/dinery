//! Listening TCP ports from `/proc/net/tcp` and `/proc/net/tcp6`, and
//! what each one serves: a web page with its title, or something else.

use dine_proto::ports::{PortInfo, PortKind};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LISTEN: &str = "0A";

/// The most a probe reads from one answer.
pub const READ_CAP: usize = 64 * 1024;

/// Redirects a probe follows, all on the same server.
const MAX_REDIRECTS: usize = 3;

/// The most ports probed and listed.
pub const MAX_PORTS: usize = 64;

/// How often a port that stays open is probed again, so a dev server
/// that finishes booting gets its title.
pub const REPROBE_SECS: u64 = 30;

/// Per port: when it was last probed, in Unix seconds, and what it said.
pub type Seen = BTreeMap<u16, (u64, PortInfo)>;

/// What each listening port serves. Ports new since `seen`, or not probed
/// for [`REPROBE_SECS`], are probed now, in parallel; ports no longer
/// listening are forgotten, so one that comes back is probed at once.
pub fn survey(
    seen: &mut Seen,
    listening: &[u16],
    now: u64,
    probe: impl Fn(u16) -> PortInfo + Sync,
) -> Vec<PortInfo> {
    let listening = &listening[..listening.len().min(MAX_PORTS)];
    seen.retain(|p, _| listening.contains(p));
    let due: Vec<u16> = listening
        .iter()
        .copied()
        .filter(|p| {
            seen.get(p)
                .is_none_or(|(at, _)| now < *at || now >= at.saturating_add(REPROBE_SECS))
        })
        .collect();
    let probe = &probe;
    let found: Vec<(u16, PortInfo)> = std::thread::scope(|s| {
        let handles: Vec<_> = due
            .iter()
            .map(|&p| (p, s.spawn(move || probe(p))))
            .collect();
        handles
            .into_iter()
            .filter_map(|(p, h)| Some((p, h.join().ok()?)))
            .collect()
    });
    for (port, info) in found {
        seen.insert(port, (now, PortInfo { port, ..info }));
    }
    listening
        .iter()
        .filter_map(|p| seen.get(p).map(|(_, i)| i.clone()))
        .collect()
}

/// Asks the server on `port` for `/` with a plain HTTP/1.1 GET over
/// connections from `connect`, and reads the page's title. Redirects are
/// followed only to a path on the same server. Anything that does not
/// answer like HTTP is `Other`.
pub fn probe<S: Read + Write>(port: u16, mut connect: impl FnMut() -> io::Result<S>) -> PortInfo {
    let mut path = "/".to_owned();
    let mut kind = PortKind::Other;
    for _ in 0..=MAX_REDIRECTS {
        let Ok(mut s) = connect() else { break };
        match exchange(&mut s, port, &path) {
            Reply::NotHttp => break,
            Reply::Page(title) => {
                return PortInfo {
                    port,
                    title,
                    kind: PortKind::Http,
                };
            }
            Reply::Redirect(to) => {
                kind = PortKind::Http;
                match same_server(&to, port) {
                    Some(p) => path = p,
                    None => break,
                }
            }
        }
    }
    PortInfo {
        port,
        title: None,
        kind,
    }
}

#[derive(Debug, PartialEq)]
enum Reply {
    NotHttp,
    Redirect(String),
    Page(Option<String>),
}

fn exchange(s: &mut (impl Read + Write), port: u16, path: &str) -> Reply {
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost:{port}\r\nUser-Agent: dine-guest\r\nAccept: text/html\r\nConnection: close\r\n\r\n"
    );
    if s.write_all(req.as_bytes()).and_then(|_| s.flush()).is_err() {
        return Reply::NotHttp;
    }
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while buf.len() < READ_CAP {
        if let Some(r) = reply(&buf, false) {
            return r;
        }
        let want = (READ_CAP - buf.len()).min(chunk.len());
        match s.read(&mut chunk[..want]) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    reply(&buf, true).unwrap_or(Reply::NotHttp)
}

/// What the bytes read so far say, or `None` while more could change it.
/// `complete` means no more are coming.
fn reply(buf: &[u8], complete: bool) -> Option<Reply> {
    let prefix = &buf[..buf.len().min(5)];
    if !b"HTTP/".starts_with(prefix) {
        return Some(Reply::NotHttp);
    }
    let Some(head_len) = find(buf, b"\r\n\r\n") else {
        return (complete && prefix.len() == 5).then_some(Reply::Page(None));
    };
    let head = String::from_utf8_lossy(&buf[..head_len]);
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1).filter(|s| s.len() == 3);
    let Some(status) = status.and_then(|s| s.parse::<u16>().ok()) else {
        return Some(Reply::NotHttp);
    };
    let headers: Vec<(String, &str)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim()))
        .collect();
    let header = |name: &str| headers.iter().find(|(k, _)| k == name).map(|(_, v)| *v);
    if matches!(status, 301 | 302 | 303 | 307 | 308)
        && let Some(to) = header("location")
    {
        return Some(Reply::Redirect(to.to_owned()));
    }
    let raw = &buf[head_len + 4..];
    let chunked =
        header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let (body, done) = if chunked {
        dechunk(raw)
    } else {
        match header("content-length").and_then(|v| v.parse::<usize>().ok()) {
            Some(n) => (raw[..raw.len().min(n)].to_vec(), raw.len() >= n),
            None => (raw.to_vec(), false),
        }
    };
    let html = String::from_utf8_lossy(&body);
    let title = page_title(&html);
    let head_over = html.to_ascii_lowercase().contains("</head");
    (title.is_some() || head_over || done || complete).then_some(Reply::Page(title))
}

/// The body of a chunked answer so far, and whether its last chunk came.
fn dechunk(mut raw: &[u8]) -> (Vec<u8>, bool) {
    let mut body = Vec::new();
    while let Some(eol) = find(raw, b"\r\n") {
        let line = String::from_utf8_lossy(&raw[..eol]);
        let size = line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size, 16) else {
            break;
        };
        if size == 0 {
            return (body, true);
        }
        raw = &raw[eol + 2..];
        body.extend_from_slice(&raw[..raw.len().min(size)]);
        let Some(next) = raw.get(size.saturating_add(2)..) else {
            break;
        };
        raw = next;
    }
    (body, false)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The path to request next when `location` points at the same server,
/// `localhost` or `127.0.0.1` on `port` over plain HTTP. Anywhere else
/// is `None`, as is a path a request line cannot carry as it is.
fn same_server(location: &str, port: u16) -> Option<String> {
    let path = if location.starts_with('/') && !location.starts_with("//") {
        location.to_owned()
    } else {
        let scheme = location.get(..7)?;
        if !scheme.eq_ignore_ascii_case("http://") {
            return None;
        }
        let rest = &location[7..];
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let host = rest[..end].to_ascii_lowercase();
        let ours = ["localhost", "127.0.0.1"]
            .iter()
            .any(|h| host == format!("{h}:{port}") || (port == 80 && host == *h));
        if !ours {
            return None;
        }
        match &rest[end..] {
            "" => "/".to_owned(),
            p if p.starts_with('/') => p.to_owned(),
            p => format!("/{p}"),
        }
    };
    let path = path.split('#').next().unwrap_or("/");
    path.bytes()
        .all(|b| (0x21..0x7f).contains(&b))
        .then(|| path.to_owned())
}

/// Parses the text of the proc files. Lines that do not parse are skipped,
/// and so are the ports `dine-guest services` holds for dined.
pub fn listening_ports(tables: &[&str]) -> Vec<u16> {
    listening_ports_except(tables, &[])
}

/// `listening_ports`, without `held`: the ports the services keeper holds
/// for dined (a credential plug-in's among them), which are dine's.
pub fn listening_ports_except(tables: &[&str], held: &[u16]) -> Vec<u16> {
    let mut ports: Vec<u16> = tables
        .iter()
        .flat_map(|t| t.lines().skip(1))
        .filter_map(|line| {
            let mut cols = line.split_whitespace();
            let local = cols.nth(1)?;
            let state = cols.nth(1)?;
            if state != LISTEN {
                return None;
            }
            let (_, port) = local.rsplit_once(':')?;
            if port.len() != 4 {
                return None;
            }
            u16::from_str_radix(port, 16).ok().filter(|p| {
                *p != 0 && !dine_proto::mux::SERVICE_PORTS.contains(p) && !held.contains(p)
            })
        })
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// The text of the first `<title>` element outside comments, decoded and
/// cleaned for display. `None` when there is none, it is empty, or it is
/// never closed (a page cut short or malformed).
pub fn page_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(at) = lower[i..].find('<').map(|n| n + i) {
        let rest = &lower[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            i = at + 4 + comment.find("-->")? + 3;
            continue;
        }
        let after = rest.as_bytes().get(6).copied();
        if rest.starts_with("<title")
            && after.is_some_and(|b| b == b'>' || b == b'/' || b.is_ascii_whitespace())
        {
            let start = at + rest.find('>')? + 1;
            let end = start + lower[start..].find("</title")?;
            return dine_proto::ports::clean_title(&decode_entities(&strip_tags(
                &html[start..end],
            )));
        }
        i = at + 1;
    }
    None
}

/// Drops `<...>` tags, keeping the text between them.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Decodes numeric references and the named entities titles commonly
/// use. Anything else stays as written.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest[1..]
            .find(';')
            .filter(|n| *n <= 10)
            .and_then(|n| entity(&rest[1..1 + n]).map(|c| (c, n + 2)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => num.parse(),
        };
        return code.ok().and_then(char::from_u32);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '\u{2013}',
        "mdash" => '\u{2014}',
        "middot" => '\u{b7}',
        "bull" => '\u{2022}',
        "hellip" => '\u{2026}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "trade" => '\u{2122}',
        _ => return None,
    })
}

/// How long one port's probe may take, redirects included.
const PROBE_TIME: Duration = Duration::from_secs(1);

/// What each listening port serves, probing over loopback inside the
/// sandbox. What was probed is kept in `ports.json` under
/// [`crate::run_dir`] between runs.
pub fn report() -> Vec<PortInfo> {
    let file = crate::run_dir().join("ports.json");
    let mut seen: Seen = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let infos = survey(&mut seen, &read(), now, |port| {
        let deadline = Instant::now() + PROBE_TIME;
        probe(port, || Deadlined::connect(port, deadline))
    });
    let tmp = file.with_extension("json.tmp");
    let saved = serde_json::to_vec(&seen)
        .map_err(io::Error::other)
        .and_then(|b| {
            std::fs::write(&tmp, b)?;
            std::fs::rename(&tmp, &file)
        });
    if let Err(e) = saved {
        eprintln!(
            "dine-guest: cannot keep probed ports in {}: {e}",
            file.display()
        );
    }
    infos
}

/// A TCP connection that fails with `TimedOut` once `deadline` passes.
struct Deadlined {
    s: TcpStream,
    deadline: Instant,
}

impl Deadlined {
    fn connect(port: u16, deadline: Instant) -> io::Result<Deadlined> {
        let addrs: [SocketAddr; 2] = [
            (Ipv4Addr::LOCALHOST, port).into(),
            (Ipv6Addr::LOCALHOST, port).into(),
        ];
        let mut last = io::Error::from(io::ErrorKind::TimedOut);
        for a in addrs {
            match TcpStream::connect_timeout(&a, Self::left(deadline)?) {
                Ok(s) => return Ok(Deadlined { s, deadline }),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn left(deadline: Instant) -> io::Result<Duration> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(left)
    }
}

impl Read for Deadlined {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.s.set_read_timeout(Some(Self::left(self.deadline)?))?;
        self.s.read(buf)
    }
}

impl Write for Deadlined {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.s.set_write_timeout(Some(Self::left(self.deadline)?))?;
        self.s.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.s.flush()
    }
}

pub fn read() -> Vec<u16> {
    let tables: Vec<String> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect();
    listening_ports_except(
        &tables.iter().map(String::as_str).collect::<Vec<_>>(),
        &crate::services::held(),
    )
}
