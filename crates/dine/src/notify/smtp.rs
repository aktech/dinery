//! A small SMTP client (RFC 5321) for dined's own emails: TLS from the start
//! or STARTTLS, AUTH PLAIN or LOGIN, one recipient. Blocking, so dined runs
//! it on a blocking thread; every read and write has a timeout.

use data_encoding::BASE64;
use dine_proto::notify::Security;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REPLY: usize = 64 * 1024;

pub trait Io: Read + Write + Send {}
impl<T: Read + Write + Send> Io for T {}

/// Turns a plain connection into a TLS one, for STARTTLS.
pub type Upgrade<'a> = &'a dyn Fn(Box<dyn Io>) -> std::io::Result<Box<dyn Io>>;

pub struct Login<'a> {
    pub username: &'a str,
    pub password: &'a str,
}

#[derive(Debug, thiserror::Error)]
pub enum SmtpError {
    #[error("could not reach {0}: {1}")]
    Connect(String, std::io::Error),
    #[error("the connection broke: {0}")]
    Io(#[from] std::io::Error),
    #[error("TLS: {0}")]
    Tls(String),
    #[error(
        "the server does not offer STARTTLS, so nothing was sent; use TLS (port 465) or a server that offers it"
    )]
    NoStartTls,
    #[error("the server offers no sign-in dine supports (PLAIN or LOGIN)")]
    NoAuth,
    #[error("the server answered {code}: {text}")]
    Refused { code: u16, text: String },
    #[error("the server's answer made no sense: {0}")]
    Garbled(String),
}

impl SmtpError {
    /// Trying again will not help: the server refused for good (5xx).
    pub fn permanent(&self) -> bool {
        matches!(self, SmtpError::Refused { code, .. } if (500..600).contains(code))
            || matches!(self, SmtpError::NoStartTls | SmtpError::NoAuth)
    }
}

pub struct Server<'a> {
    pub host: &'a str,
    pub port: u16,
    pub security: Security,
    pub login: Option<Login<'a>>,
}

/// Connects, secures the connection and sends `message` to `to`.
pub fn send(s: &Server, from: &str, to: &str, message: &[u8]) -> Result<(), SmtpError> {
    let target = format!("{}:{}", s.host, s.port);
    let addr = target
        .to_socket_addrs()
        .map_err(|e| SmtpError::Connect(target.clone(), e))?
        .next()
        .ok_or_else(|| SmtpError::Connect(target.clone(), std::io::ErrorKind::NotFound.into()))?;
    let tcp = TcpStream::connect_timeout(&addr, TIMEOUT)
        .map_err(|e| SmtpError::Connect(target.clone(), e))?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    let host = s.host.to_owned();
    let tls = move |io: Box<dyn Io>| -> std::io::Result<Box<dyn Io>> {
        let config = crate::push::tls_config().map_err(std::io::Error::other)?;
        let name =
            rustls::pki_types::ServerName::try_from(host.clone()).map_err(std::io::Error::other)?;
        let conn =
            rustls::ClientConnection::new(Arc::new(config), name).map_err(std::io::Error::other)?;
        Ok(Box::new(rustls::StreamOwned::new(conn, io)))
    };
    match s.security {
        Security::Tls => {
            let io = tls(Box::new(tcp)).map_err(|e| SmtpError::Tls(e.to_string()))?;
            converse(io, None, s.login.as_ref().map(copy), from, to, message)
        }
        Security::StartTls => converse(
            Box::new(tcp),
            Some(&tls),
            s.login.as_ref().map(copy),
            from,
            to,
            message,
        ),
    }
}

fn copy<'a>(l: &Login<'a>) -> Login<'a> {
    Login {
        username: l.username,
        password: l.password,
    }
}

/// The conversation on a connected stream. With `starttls`, nothing but
/// EHLO and STARTTLS is sent before the stream is upgraded through it.
pub fn converse(
    io: Box<dyn Io>,
    starttls: Option<Upgrade>,
    login: Option<Login>,
    from: &str,
    to: &str,
    message: &[u8],
) -> Result<(), SmtpError> {
    let mut c = Conn { io };
    c.expect(220)?;
    let mut caps = c.ehlo()?;
    if let Some(upgrade) = starttls {
        if !caps.iter().any(|l| l.eq_ignore_ascii_case("STARTTLS")) {
            let _ = c.command("QUIT");
            return Err(SmtpError::NoStartTls);
        }
        c.command("STARTTLS")?;
        c.expect(220)?;
        c.io = upgrade(c.io).map_err(|e| SmtpError::Tls(e.to_string()))?;
        caps = c.ehlo()?;
    }
    if let Some(l) = login {
        let auth: Vec<String> = caps
            .iter()
            .filter_map(|c| {
                let u = c.to_ascii_uppercase();
                u.strip_prefix("AUTH ")
                    .or(u.strip_prefix("AUTH="))
                    .map(str::to_owned)
            })
            .flat_map(|m| m.split(' ').map(str::to_owned).collect::<Vec<_>>())
            .collect();
        if auth.iter().any(|m| m == "PLAIN") {
            let token = BASE64.encode(format!("\0{}\0{}", l.username, l.password).as_bytes());
            c.command(&format!("AUTH PLAIN {token}"))?;
            c.expect(235)?;
        } else if auth.iter().any(|m| m == "LOGIN") {
            c.command("AUTH LOGIN")?;
            c.expect(334)?;
            c.command(&BASE64.encode(l.username.as_bytes()))?;
            c.expect(334)?;
            c.command(&BASE64.encode(l.password.as_bytes()))?;
            c.expect(235)?;
        } else {
            let _ = c.command("QUIT");
            return Err(SmtpError::NoAuth);
        }
    }
    c.command(&format!("MAIL FROM:<{from}>"))?;
    c.expect(250)?;
    c.command(&format!("RCPT TO:<{to}>"))?;
    c.expect_any(&[250, 251])?;
    c.command("DATA")?;
    c.expect(354)?;
    c.io.write_all(&dot_stuff(message))?;
    c.io.write_all(b".\r\n")?;
    c.io.flush()?;
    c.expect(250)?;
    let _ = c.command("QUIT");
    Ok(())
}

/// Doubles a dot that starts a line, and ends the message with CRLF.
fn dot_stuff(m: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(m.len() + 8);
    let mut start = true;
    for &b in m {
        if start && b == b'.' {
            out.push(b'.');
        }
        out.push(b);
        start = b == b'\n';
    }
    if !out.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out
}

struct Conn {
    io: Box<dyn Io>,
}

impl Conn {
    fn command(&mut self, line: &str) -> Result<(), SmtpError> {
        self.io.write_all(line.as_bytes())?;
        self.io.write_all(b"\r\n")?;
        self.io.flush()?;
        Ok(())
    }

    /// One reply: its code and its lines' text. Read a byte at a time, so
    /// nothing past the reply is taken from the stream before STARTTLS.
    fn reply(&mut self) -> Result<(u16, Vec<String>), SmtpError> {
        let mut lines = Vec::new();
        let mut total = 0;
        loop {
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            while !line.ends_with(b"\r\n") {
                if self.io.read(&mut b)? == 0 {
                    return Err(SmtpError::Garbled(
                        "the server closed the connection".into(),
                    ));
                }
                line.push(b[0]);
                total += 1;
                if total > MAX_REPLY {
                    return Err(SmtpError::Garbled("reply too long".into()));
                }
            }
            let line = String::from_utf8_lossy(&line[..line.len() - 2]).into_owned();
            let code: u16 = line
                .get(..3)
                .and_then(|c| c.parse().ok())
                .ok_or_else(|| SmtpError::Garbled(line.chars().take(80).collect()))?;
            let more = line.as_bytes().get(3) == Some(&b'-');
            lines.push(line.get(4..).unwrap_or("").to_owned());
            if !more {
                return Ok((code, lines));
            }
        }
    }

    fn expect_any(&mut self, codes: &[u16]) -> Result<Vec<String>, SmtpError> {
        let (code, lines) = self.reply()?;
        if codes.contains(&code) {
            Ok(lines)
        } else {
            Err(SmtpError::Refused {
                code,
                text: lines.join(" ").chars().take(300).collect(),
            })
        }
    }

    fn expect(&mut self, code: u16) -> Result<Vec<String>, SmtpError> {
        self.expect_any(&[code])
    }

    fn ehlo(&mut self) -> Result<Vec<String>, SmtpError> {
        self.command("EHLO dine")?;
        let mut lines = self.expect(250)?;
        // The first line is the server's greeting, the rest its extensions.
        lines.remove(0);
        Ok(lines)
    }
}
