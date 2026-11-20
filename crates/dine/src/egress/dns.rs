//! DNS for sandboxes: msb sends each sandbox's questions here (its
//! `--dns-nameserver`), and this passes them to the host's resolvers and
//! the answers back, noting each question and answer. Only names, types
//! and addresses are read; nothing is changed.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

/// What a DNS message says, as far as the log cares.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    pub id: u16,
    pub response: bool,
    pub qname: String,
    pub qtype: String,
    pub rcode: String,
    /// A and AAAA addresses, CNAME targets.
    pub answers: Vec<String>,
    /// The A and AAAA addresses alone.
    pub addrs: Vec<IpAddr>,
}

/// Reads `msg`; None when it is not a DNS message with one question.
pub fn parse(msg: &[u8]) -> Option<Summary> {
    if msg.len() < 12 {
        return None;
    }
    let id = u16::from_be_bytes([msg[0], msg[1]]);
    let flags = u16::from_be_bytes([msg[2], msg[3]]);
    let qd = u16::from_be_bytes([msg[4], msg[5]]);
    let an = u16::from_be_bytes([msg[6], msg[7]]);
    if qd == 0 {
        return None;
    }
    let mut at = 12;
    let qname = name(msg, &mut at)?;
    let qtype = u16::from_be_bytes([*msg.get(at)?, *msg.get(at + 1)?]);
    at += 4;
    for _ in 1..qd {
        name(msg, &mut at)?;
        at += 4;
    }
    let mut s = Summary {
        id,
        response: flags & 0x8000 != 0,
        qname,
        qtype: type_name(qtype),
        rcode: rcode_name(flags & 0xf),
        ..Summary::default()
    };
    for _ in 0..an {
        name(msg, &mut at)?;
        let ty = u16::from_be_bytes([*msg.get(at)?, *msg.get(at + 1)?]);
        let len = u16::from_be_bytes([*msg.get(at + 8)?, *msg.get(at + 9)?]) as usize;
        let start = at + 10;
        let data = msg.get(start..start + len)?;
        match (ty, len) {
            (1, 4) => {
                let ip = IpAddr::V4(Ipv4Addr::new(data[0], data[1], data[2], data[3]));
                s.addrs.push(ip);
                s.answers.push(ip.to_string());
            }
            (28, 16) => {
                let mut o = [0u8; 16];
                o.copy_from_slice(data);
                let ip = IpAddr::V6(Ipv6Addr::from(o));
                s.addrs.push(ip);
                s.answers.push(ip.to_string());
            }
            (5, _) => {
                let mut p = start;
                if let Some(n) = name(msg, &mut p) {
                    s.answers.push(n);
                }
            }
            _ => {}
        }
        at = start + len;
    }
    Some(s)
}

/// A name at `*at`, following compression pointers; moves `*at` past it.
fn name(msg: &[u8], at: &mut usize) -> Option<String> {
    let mut out = String::new();
    let mut p = *at;
    let mut jumped = false;
    for _ in 0..128 {
        let len = *msg.get(p)? as usize;
        if len == 0 {
            if !jumped {
                *at = p + 1;
            }
            if out.is_empty() {
                out.push('.');
            }
            return Some(out);
        }
        if len & 0xc0 == 0xc0 {
            let to = ((len & 0x3f) << 8) | *msg.get(p + 1)? as usize;
            if !jumped {
                *at = p + 2;
            }
            jumped = true;
            p = to;
            continue;
        }
        let label = msg.get(p + 1..p + 1 + len)?;
        if !out.is_empty() {
            out.push('.');
        }
        for &b in label {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                out.push(b.to_ascii_lowercase() as char);
            } else {
                out.push_str(&format!("\\{b:03}"));
            }
        }
        p += 1 + len;
    }
    None
}

fn type_name(t: u16) -> String {
    match t {
        1 => "A",
        2 => "NS",
        5 => "CNAME",
        6 => "SOA",
        12 => "PTR",
        15 => "MX",
        16 => "TXT",
        28 => "AAAA",
        33 => "SRV",
        64 => "SVCB",
        65 => "HTTPS",
        255 => "ANY",
        _ => return t.to_string(),
    }
    .into()
}

fn rcode_name(c: u16) -> String {
    match c {
        0 => "NOERROR",
        1 => "FORMERR",
        2 => "SERVFAIL",
        3 => "NXDOMAIN",
        4 => "NOTIMP",
        5 => "REFUSED",
        _ => return c.to_string(),
    }
    .into()
}

/// The host's resolvers, from resolv.conf text.
pub fn resolvers(conf: &str) -> Vec<SocketAddr> {
    conf.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            (w.next() == Some("nameserver")).then(|| w.next()).flatten()
        })
        .filter_map(|a| a.split('%').next()?.parse::<IpAddr>().ok())
        .map(|ip| SocketAddr::new(ip, 53))
        .collect()
}

const ASK: Duration = Duration::from_secs(3);

/// Asks each of `upstreams` over UDP in turn; the first answer with the
/// question's id.
pub async fn ask_udp(upstreams: &[SocketAddr], query: &[u8]) -> Option<Vec<u8>> {
    let id = query.get(..2)?;
    for up in upstreams {
        let bind: SocketAddr = match up {
            SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
            SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
        };
        let Ok(sock) = tokio::net::UdpSocket::bind(bind).await else {
            continue;
        };
        if sock.connect(up).await.is_err() || sock.send(query).await.is_err() {
            continue;
        }
        let mut buf = vec![0u8; 65_535];
        let deadline = tokio::time::Instant::now() + ASK;
        while let Ok(Ok(n)) = tokio::time::timeout_at(deadline, sock.recv(&mut buf)).await {
            if buf.get(..2) == Some(id) {
                buf.truncate(n);
                return Some(buf);
            }
        }
    }
    None
}

/// Asks each of `upstreams` over TCP in turn.
pub async fn ask_tcp(upstreams: &[SocketAddr], query: &[u8]) -> Option<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    for up in upstreams {
        let attempt = async {
            let mut s = tokio::net::TcpStream::connect(up).await.ok()?;
            let mut out = (query.len() as u16).to_be_bytes().to_vec();
            out.extend_from_slice(query);
            s.write_all(&out).await.ok()?;
            let mut len = [0u8; 2];
            s.read_exact(&mut len).await.ok()?;
            let mut buf = vec![0u8; u16::from_be_bytes(len) as usize];
            s.read_exact(&mut buf).await.ok()?;
            Some(buf)
        };
        if let Ok(Some(a)) = tokio::time::timeout(ASK, attempt).await {
            return Some(a);
        }
    }
    None
}

/// Whether answer `a` was cut short to fit UDP (its TC bit).
pub fn truncated(a: &[u8]) -> bool {
    a.get(2).is_some_and(|f| f & 0x02 != 0)
}

/// An NXDOMAIN answer to `query`: a name the sandbox may not reach.
pub fn nxdomain(query: &[u8]) -> Option<Vec<u8>> {
    let mut a = servfail(query)?;
    a[3] = (a[3] & 0xf0) | 3;
    Some(a)
}

/// A SERVFAIL answer to `query`, for when no resolver answers.
pub fn servfail(query: &[u8]) -> Option<Vec<u8>> {
    if query.len() < 12 {
        return None;
    }
    let mut a = query.to_vec();
    a[2] |= 0x80; // response
    a[3] = (a[3] & 0xf0) | 2;
    Some(a)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A question for `name`, type `qtype`.
    pub(crate) fn query(id: u16, name: &str, qtype: u16) -> Vec<u8> {
        let mut m = id.to_be_bytes().to_vec();
        m.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
        for l in name.split('.') {
            m.push(l.len() as u8);
            m.extend_from_slice(l.as_bytes());
        }
        m.push(0);
        m.extend_from_slice(&qtype.to_be_bytes());
        m.extend_from_slice(&[0, 1]);
        m
    }

    /// The answer to `q`: a CNAME then A `ip`, names compressed.
    pub(crate) fn answer(q: &[u8], ip: Ipv4Addr) -> Vec<u8> {
        let mut a = q.to_vec();
        a[2] = 0x81;
        a[3] = 0x80;
        a[7] = 2;
        // CNAME to "edge" + the question name.
        a.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 7]);
        a.extend_from_slice(&[4, b'e', b'd', b'g', b'e', 0xc0, 12]);
        let cname_at = q.len() + 12;
        a.extend_from_slice(&[0xc0, cname_at as u8, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        a.extend_from_slice(&ip.octets());
        a
    }

    #[test]
    fn a_question_and_its_answer_read_back() {
        let q = query(7, "API.github.com", 1);
        let s = parse(&q).unwrap();
        assert_eq!((s.id, s.response), (7, false));
        assert_eq!(
            (s.qname.as_str(), s.qtype.as_str()),
            ("api.github.com", "A")
        );
        let a = parse(&answer(&q, Ipv4Addr::new(192, 0, 2, 7))).unwrap();
        assert!(a.response);
        assert_eq!(a.rcode, "NOERROR");
        assert_eq!(a.answers, vec!["edge.api.github.com", "192.0.2.7"]);
        assert_eq!(a.addrs, vec![IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7))]);
    }

    #[test]
    fn junk_and_pointer_loops_do_not_parse() {
        assert_eq!(parse(b"short"), None);
        let mut q = query(1, "a.b", 1);
        q[12] = 0xc0;
        q[13] = 12; // points at itself
        assert_eq!(parse(&q), None);
    }

    #[test]
    fn odd_label_bytes_are_escaped() {
        let mut q = query(1, "ab.c", 16);
        q[13] = b'\n';
        assert_eq!(parse(&q).unwrap().qname, "\\010b.c");
    }

    #[test]
    fn resolvers_come_from_resolv_conf() {
        let conf = "# x\nnameserver 127.0.0.53\nnameserver fe80::1%eth0\nsearch lan\n";
        assert_eq!(
            resolvers(conf),
            vec![
                "127.0.0.53:53".parse().unwrap(),
                "[fe80::1]:53".parse().unwrap()
            ]
        );
    }
}
