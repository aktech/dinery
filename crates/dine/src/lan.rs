//! Previews for phones on the same network as this machine, before a
//! preview domain exists. A phone cannot run the preview service worker
//! from a plain `http://` LAN address, so dined serves the preview itself:
//! a listener on its private address relays raw bytes to the sandbox port.
//!
//! The gate in front of it reads only the browser's request head, never
//! what the guest sends. A one-time link becomes an HttpOnly cookie, and a
//! connection whose first request lacks that cookie gets nowhere.

use iroh::PublicKey;
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// How long a link from the app stays usable.
const LINK_TTL: Duration = Duration::from_secs(120);
/// How long a browser stays let in after opening a link.
const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
/// The most of a request head the gate reads before giving up.
const MAX_HEAD: usize = 8 * 1024;
const LINK_PATH: &str = "/__dine/lan?t=";

/// What the gate did with a connection.
#[derive(Debug, PartialEq, Eq)]
pub enum Admit {
    /// The browser may pass. These bytes, already read, go to the sandbox first.
    Through(Vec<u8>),
    /// The gate answered the browser itself; close the connection.
    Answered,
}

/// Who made a link: a device of the fleet, or a signed-in person.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Issuer {
    Device(PublicKey),
    Person(String),
}

struct Entry {
    expires: Instant,
    issuer: Option<Issuer>,
}

pub struct LanGate {
    cookie: String,
    links: Mutex<HashMap<String, Entry>>,
    sessions: Mutex<HashMap<String, Entry>>,
    link_ttl: Duration,
    session_ttl: Duration,
}

impl Default for LanGate {
    fn default() -> Self {
        Self::new()
    }
}

impl LanGate {
    pub fn new() -> Self {
        Self::with_ttls(LINK_TTL, SESSION_TTL)
    }

    pub fn with_ttls(link_ttl: Duration, session_ttl: Duration) -> Self {
        LanGate {
            // Cookies ignore ports, so each gate on this address needs its own name.
            cookie: format!("dine_{}", random_hex(8)),
            links: Mutex::default(),
            sessions: Mutex::default(),
            link_ttl,
            session_ttl,
        }
    }

    /// A new one-time token for the link `/__dine/lan?t=<token>`.
    pub fn issue(&self, issuer: Option<Issuer>) -> String {
        let token = random_hex(32);
        let entry = Entry {
            expires: Instant::now() + self.link_ttl,
            issuer,
        };
        self.links.lock().unwrap().insert(token.clone(), entry);
        token
    }

    /// Ends the links and sessions made by devices or people that
    /// `allowed` rejects.
    pub fn keep_issuers(&self, allowed: impl Fn(&Issuer) -> bool) {
        let keep = |e: &Entry| e.issuer.as_ref().is_none_or(&allowed);
        self.links.lock().unwrap().retain(|_, e| keep(e));
        self.sessions.lock().unwrap().retain(|_, e| keep(e));
    }

    pub async fn admit(
        &self,
        conn: &mut (impl AsyncRead + AsyncWrite + Unpin),
    ) -> io::Result<Admit> {
        let Some(head) = read_head(conn).await? else {
            reply(conn, "431 Request Header Fields Too Large", "", "").await?;
            return Ok(Admit::Answered);
        };
        let text = String::from_utf8_lossy(&head);
        let target = text.split_whitespace().nth(1).unwrap_or("");
        if let Some(token) = target.strip_prefix(LINK_PATH) {
            let Some(issuer) = take_live(&self.links, token) else {
                return refuse(
                    conn,
                    "This preview link has expired or was already used. Open it again from dine.",
                )
                .await;
            };
            let session = random_hex(32);
            let entry = Entry {
                expires: Instant::now() + self.session_ttl,
                issuer,
            };
            self.sessions.lock().unwrap().insert(session.clone(), entry);
            let cookie = format!(
                "set-cookie: {}={session}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}\r\nlocation: /\r\n",
                self.cookie,
                self.session_ttl.as_secs()
            );
            reply(conn, "302 Found", &cookie, "").await?;
            return Ok(Admit::Answered);
        }
        if self.has_session(&text) {
            return Ok(Admit::Through(head));
        }
        refuse(conn, "Open this preview from dine.").await
    }

    fn has_session(&self, head: &str) -> bool {
        let prefix = format!("{}=", self.cookie);
        let now = Instant::now();
        let sessions = self.sessions.lock().unwrap();
        head.lines()
            .take_while(|l| !l.is_empty())
            .filter_map(|l| {
                let (name, value) = l.split_once(':')?;
                name.eq_ignore_ascii_case("cookie").then_some(value)
            })
            .flat_map(|v| v.split(';'))
            .filter_map(|c| c.trim().strip_prefix(prefix.as_str()))
            .any(|v| sessions.get(v).is_some_and(|e| e.expires > now))
    }
}

/// The address LAN previews listen on. `setting` is `DINE_LAN_ADDR`: `off`,
/// or an address to use instead of the detected one. Only private and
/// tailnet (100.64.0.0/10) addresses qualify, so previews never listen on
/// a public interface.
pub fn choose_addr(
    setting: Option<&str>,
    detected: Option<IpAddr>,
) -> Result<Option<Ipv4Addr>, String> {
    let lan =
        |ip: Ipv4Addr| ip.is_private() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64);
    match setting.map(str::trim) {
        Some("off") => Ok(None),
        Some(s) => match s.parse::<Ipv4Addr>() {
            Ok(ip) if lan(ip) => Ok(Some(ip)),
            _ => Err(format!(
                "DINE_LAN_ADDR={s:?} is not a private or tailnet IPv4 address (or \"off\")"
            )),
        },
        None => Ok(match detected {
            Some(IpAddr::V4(ip)) if ip.is_private() => Some(ip),
            _ => None,
        }),
    }
}

/// The address this machine uses to reach the internet. Connecting a UDP
/// socket sends nothing; it only makes the OS pick a source address.
pub fn detect_addr() -> Option<IpAddr> {
    let s = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect(("192.0.2.1", 9)).ok()?;
    Some(s.local_addr().ok()?.ip())
}

/// Removes a live entry and returns who issued it.
fn take_live(map: &Mutex<HashMap<String, Entry>>, key: &str) -> Option<Option<Issuer>> {
    let mut map = map.lock().unwrap();
    let now = Instant::now();
    map.retain(|_, e| e.expires > now);
    map.remove(key).map(|e| e.issuer)
}

/// Reads up to the end of the request head; `None` if it is too long.
async fn read_head(conn: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    loop {
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            return Ok(Some(buf));
        }
        if buf.len() >= MAX_HEAD {
            return Ok(None);
        }
        let n = conn
            .read(&mut chunk[..(MAX_HEAD - buf.len()).min(2048)])
            .await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

async fn refuse(conn: &mut (impl AsyncWrite + Unpin), message: &str) -> io::Result<Admit> {
    let body = format!(
        "<!doctype html><meta name=viewport content=\"width=device-width\"><title>dine</title><p style=\"font:16px system-ui;margin:2em\">{message}</p>"
    );
    reply(
        conn,
        "403 Forbidden",
        "content-type: text/html; charset=utf-8\r\n",
        &body,
    )
    .await?;
    Ok(Admit::Answered)
}

async fn reply(
    conn: &mut (impl AsyncWrite + Unpin),
    status: &str,
    headers: &str,
    body: &str,
) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\n{headers}content-length: {}\r\ncache-control: no-store\r\nreferrer-policy: no-referrer\r\nconnection: close\r\n\r\n",
        body.len()
    );
    conn.write_all(head.as_bytes()).await?;
    conn.write_all(body.as_bytes()).await?;
    conn.shutdown().await
}

pub(crate) fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("the OS random source works");
    data_encoding::HEXLOWER.encode(&b)
}
