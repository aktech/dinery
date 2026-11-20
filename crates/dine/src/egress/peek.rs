//! What the first bytes a sandbox sends on a connection say about where it
//! goes: the server name of a TLS ClientHello, the Host of an HTTP request.
//! Read only; nothing here keeps or returns what the bytes carry beyond
//! the name.

/// What the first bytes are, once enough of them came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum First {
    /// A TLS ClientHello, with its server name if it sent one.
    Tls { sni: Option<String> },
    /// An HTTP/1 request, with its Host if it sent one.
    Http { host: Option<String> },
    /// Something else.
    Other,
    /// Not enough bytes yet to tell.
    More,
}

/// The longest first message looked at; past it, `Other`.
pub const MAX: usize = 16 * 1024;

/// What `buf`, the first bytes of a connection, is.
pub fn first(buf: &[u8]) -> First {
    if buf.is_empty() {
        return First::More;
    }
    if buf[0] == 0x16 {
        return tls(buf);
    }
    if looks_http(buf) {
        return http(buf);
    }
    First::Other
}

const METHODS: &[&str] = &[
    "GET ", "POST ", "PUT ", "DELETE ", "HEAD ", "OPTIONS ", "PATCH ", "CONNECT ", "TRACE ",
];

fn looks_http(buf: &[u8]) -> bool {
    METHODS.iter().any(|m| {
        let m = m.as_bytes();
        let n = m.len().min(buf.len());
        buf[..n] == m[..n]
    })
}

fn http(buf: &[u8]) -> First {
    let Some(end) = find(buf, b"\r\n\r\n") else {
        return if buf.len() >= MAX {
            First::Http { host: None }
        } else {
            First::More
        };
    };
    let head = String::from_utf8_lossy(&buf[..end]);
    let host = head.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("host")
            .then(|| clean_host(v.trim()))
            .flatten()
    });
    First::Http { host }
}

/// A Host header's name, without its port; None when it is not a name.
fn clean_host(v: &str) -> Option<String> {
    let name = if let Some(rest) = v.strip_prefix('[') {
        rest.split(']').next()?
    } else {
        v.rsplit_once(':').map_or(v, |(h, p)| {
            if p.bytes().all(|b| b.is_ascii_digit()) {
                h
            } else {
                v
            }
        })
    };
    valid_name(name).then(|| name.to_ascii_lowercase())
}

fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 253
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// A TLS record holding a ClientHello: its server name.
fn tls(buf: &[u8]) -> First {
    if buf.len() < 5 {
        return First::More;
    }
    let rec_len = u16::from_be_bytes([buf[3], buf[4]]) as usize;
    // A ClientHello can span records; the first holds its start, and the
    // server name sits early in nearly every one. Look at what has come.
    let have = &buf[5..buf.len().min(5 + rec_len)];
    match hello_sni(have) {
        Some(sni) => First::Tls { sni },
        None if buf.len() < 5 + rec_len && buf.len() < MAX => First::More,
        None => First::Tls { sni: None },
    }
}

/// Some(name or None) once the handshake message is parsed far enough,
/// None when more bytes are needed.
fn hello_sni(b: &[u8]) -> Option<Option<String>> {
    let mut r = Reader(b);
    if r.u8()? != 1 {
        return Some(None);
    }
    r.skip(3)?; // length
    r.skip(2 + 32)?; // version, random
    let sid = r.u8()? as usize;
    r.skip(sid)?;
    let suites = r.u16()? as usize;
    r.skip(suites)?;
    let comp = r.u8()? as usize;
    r.skip(comp)?;
    if r.0.is_empty() {
        return Some(None);
    }
    let ext_len = r.u16()? as usize;
    let mut exts = Reader(r.take(ext_len.min(r.0.len()))?);
    while exts.0.len() >= 4 {
        let ty = exts.u16()?;
        let len = exts.u16()? as usize;
        let body = exts.take(len)?;
        if ty == 0 {
            let mut s = Reader(body);
            s.skip(2)?; // list length
            while !s.0.is_empty() {
                let kind = s.u8()?;
                let n = s.u16()? as usize;
                let name = s.take(n)?;
                if kind == 0 {
                    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
                    return Some(valid_name(&name).then_some(name));
                }
            }
            return Some(None);
        }
    }
    if ext_len > r.0.len() {
        // The extensions run past what came: more is needed.
        return None;
    }
    Some(None)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(drop)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A real ClientHello for `name`, as rustls sends it.
    pub(crate) fn client_hello(name: &str) -> Vec<u8> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let cfg = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
        let server = rustls::pki_types::ServerName::try_from(name.to_string()).unwrap();
        let mut c = rustls::ClientConnection::new(std::sync::Arc::new(cfg), server).unwrap();
        let mut out = Vec::new();
        c.write_tls(&mut out).unwrap();
        out
    }

    #[test]
    fn a_client_hello_names_its_server() {
        let hello = client_hello("API.GitHub.com");
        assert_eq!(
            first(&hello),
            First::Tls {
                sni: Some("api.github.com".into())
            }
        );
    }

    #[test]
    fn part_of_a_client_hello_asks_for_more() {
        let hello = client_hello("api.github.com");
        assert_eq!(first(&hello[..40]), First::More);
        assert_eq!(first(&hello[..3]), First::More);
    }

    #[test]
    fn an_http_request_names_its_host_without_the_port() {
        let req = b"GET /x?token=s3cr3t HTTP/1.1\r\nHost: Example.com:8080\r\nCookie: a=b\r\n\r\n";
        assert_eq!(
            first(req),
            First::Http {
                host: Some("example.com".into())
            }
        );
        assert_eq!(first(b"GET / HTTP/1.1\r\nHo"), First::More);
        assert_eq!(first(b"GE"), First::More);
    }

    #[test]
    fn other_protocols_are_other() {
        assert_eq!(first(b"SSH-2.0-OpenSSH_9.6\r\n"), First::Other);
        assert_eq!(first(b"\x00\x01binary"), First::Other);
    }

    #[test]
    fn a_name_with_odd_bytes_is_not_taken() {
        let req = b"GET / HTTP/1.1\r\nHost: evil\x1b[31m.com\r\n\r\n";
        assert_eq!(first(req), First::Http { host: None });
    }
}
