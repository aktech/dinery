//! The SDK for writing a dine credential plug-in in Rust, and the reference
//! Redis plug-in built on it ([`redis`]).
//!
//! dined runs a plug-in once per sandbox and credential, with a private
//! socket on fd 3 (`dine_proto::cred_plugin` is the contract). The plug-in
//! takes the socket with [`connect`], which answers dined's hello and reads
//! the credential ([`Start`]: its fields, its real secrets, and the
//! placeholder the sandbox's clients log in with). [`Plugin::serve`] then
//! calls the handler on a thread of its own for each client connection
//! ([`Session`]); the handler checks the client's placeholder with
//! [`placeholder_ok`], reaches the real server with [`Session::dial`]
//! (dined connects, since the plug-in may not open sockets itself), logs in
//! with the real secret, and relays.
//!
//! dined runs the plug-in confined: it cannot create sockets, start
//! programs, write files or read /proc. Everything here is blocking and
//! uses only std threads. Nothing here prints or sends a secret.

pub mod redis;
pub mod wire;

use dine_proto::cred_plugin::{
    CAP_DIAL, FromPlugin, MAX_REASON, SOCKET_FD, ToPlugin, WIRE_VERSION,
};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::net::TcpStream;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use wire::invalid;

/// How long [`Session::dial`] waits for dined's answer. dined gives up on a
/// connection well before this.
const DIAL_WAIT: Duration = Duration::from_secs(120);

/// The credential a plug-in serves, from dined's `start` message.
#[derive(Clone)]
pub struct Start {
    /// The credential's name, as the sandbox knows it.
    pub credential: String,
    /// The sandbox it serves.
    pub sandbox: String,
    /// What the sandbox's clients log in with. Not secret: it opens
    /// nothing but a session with this plug-in.
    pub placeholder: String,
    /// The credential's fields that are not secret.
    pub fields: BTreeMap<String, String>,
    /// The real secrets. Never send them toward the client or print them.
    pub secrets: BTreeMap<String, String>,
}

impl std::fmt::Debug for Start {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Start")
            .field("credential", &self.credential)
            .field("sandbox", &self.sandbox)
            .field("fields", &self.fields)
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

/// Takes the socket to dined on fd 3 and does the handshake. Call it once.
pub fn connect() -> io::Result<(Plugin, Start)> {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::SeqCst) {
        return Err(io::Error::other("the socket to dined is already taken"));
    }
    Plugin::from_fd(socket_fd())
}

#[allow(unsafe_code)]
fn socket_fd() -> OwnedFd {
    use std::os::fd::FromRawFd;
    // SAFETY: dined starts the plug-in with its socket on fd 3, which
    // nothing else in the process owns, and `connect` takes it only once.
    unsafe { OwnedFd::from_raw_fd(SOCKET_FD) }
}

/// The plug-in's end of its socket to dined.
pub struct Plugin {
    shared: Arc<Shared>,
}

struct Shared {
    sock: OwnedFd,
    next_dial: AtomicU64,
    dials: Mutex<Dials>,
}

/// Dials waiting for dined's answer, by number. `closed` once serving is
/// over: no answer comes after that.
#[derive(Default)]
struct Dials {
    waiting: HashMap<u64, mpsc::SyncSender<io::Result<TcpStream>>>,
    closed: bool,
}

impl Shared {
    fn send(&self, msg: &FromPlugin) -> io::Result<()> {
        wire::send(&self.sock, msg, None)
    }
}

impl Plugin {
    /// Does the handshake on a socket to dined: answers its hello (it must
    /// offer wire version 1 and dialing) and reads the credential.
    pub fn from_fd(sock: OwnedFd) -> io::Result<(Plugin, Start)> {
        let shared = Arc::new(Shared {
            sock,
            next_dial: AtomicU64::new(1),
            dials: Mutex::default(),
        });
        let plugin = Plugin { shared };
        match plugin.handshake() {
            Ok(start) => Ok((plugin, start)),
            Err(e) => {
                plugin.fatal(&e.to_string());
                Err(e)
            }
        }
    }

    fn handshake(&self) -> io::Result<Start> {
        let (versions, capabilities) = match self.recv_plain()? {
            ToPlugin::Hello {
                versions,
                capabilities,
            } => (versions, capabilities),
            other => return Err(unexpected(&other, "hello")),
        };
        if !versions.contains(&WIRE_VERSION) {
            return Err(invalid(format!(
                "dined offers wire versions {versions:?}, and this plug-in speaks version {WIRE_VERSION}"
            )));
        }
        if !capabilities.iter().any(|c| c == CAP_DIAL) {
            return Err(invalid(format!(
                "dined does not offer the {CAP_DIAL:?} capability this plug-in needs"
            )));
        }
        self.shared.send(&FromPlugin::Hello {
            version: WIRE_VERSION,
            capabilities: vec![CAP_DIAL.into()],
        })?;
        match self.recv_plain()? {
            ToPlugin::Start {
                credential,
                sandbox,
                placeholder,
                fields,
                secrets,
            } => Ok(Start {
                credential,
                sandbox,
                placeholder,
                fields,
                secrets,
            }),
            other => Err(unexpected(&other, "start")),
        }
    }

    /// The next message, which must not carry an fd.
    fn recv_plain(&self) -> io::Result<ToPlugin> {
        match wire::recv(&self.shared.sock)? {
            None => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "dined closed the socket",
            )),
            Some((msg, None)) => Ok(msg),
            Some((msg, Some(_))) => Err(invalid(format!(
                "dined sent a socket with a {} message, which carries none",
                kind(&msg)
            ))),
        }
    }

    /// Tells dined the plug-in is ready, then serves until dined says to
    /// stop or closes the socket (`Ok`), or breaks the protocol (`Err`).
    /// Each client connection runs `handler` on a thread of its own.
    pub fn serve(self, handler: impl Fn(Session) + Send + Sync + 'static) -> io::Result<()> {
        self.shared.send(&FromPlugin::Ready)?;
        let handler = Arc::new(handler);
        let served = self.serve_loop(&handler);
        // Fail the dials still waiting: their answers will not come.
        let mut dials = lock(&self.shared.dials);
        dials.closed = true;
        dials.waiting.clear();
        served
    }

    fn serve_loop(
        &self,
        handler: &Arc<impl Fn(Session) + Send + Sync + 'static>,
    ) -> io::Result<()> {
        loop {
            let Some((msg, fd)) = wire::recv(&self.shared.sock)? else {
                return Ok(());
            };
            match (msg, fd) {
                (ToPlugin::Conn { conn }, Some(fd)) => {
                    let session = Session {
                        conn,
                        client: UnixStream::from(fd),
                        shared: self.shared.clone(),
                        ended: AtomicBool::new(false),
                    };
                    let handler = handler.clone();
                    // A thread that cannot start drops its session, which
                    // ends it.
                    if let Err(e) = std::thread::Builder::new()
                        .name(format!("conn-{conn}"))
                        .spawn(move || handler(session))
                    {
                        eprintln!("connection {conn}: no thread for it: {e}");
                    }
                }
                (ToPlugin::Conn { .. }, None) => {
                    return Err(invalid(
                        "dined sent a conn message without its socket".into(),
                    ));
                }
                (ToPlugin::Dialed { dial, error }, fd) => {
                    let result = match (error, fd) {
                        (None, Some(fd)) => Ok(TcpStream::from(fd)),
                        (Some(why), None) => Err(io::Error::new(
                            io::ErrorKind::ConnectionRefused,
                            format!("dined could not connect: {why}"),
                        )),
                        (None, None) => {
                            Err(io::Error::other("dined answered the dial with no socket"))
                        }
                        (Some(_), Some(_)) => {
                            return Err(invalid("dined sent a socket with a failed dial".into()));
                        }
                    };
                    // Nobody waits for a dial that timed out: its socket closes.
                    if let Some(waiting) = lock(&self.shared.dials).waiting.remove(&dial) {
                        let _ = waiting.send(result);
                    }
                }
                (ToPlugin::Shutdown { .. }, None) => return Ok(()),
                (msg, Some(_)) => {
                    return Err(invalid(format!(
                        "dined sent a socket with a {} message, which carries none",
                        kind(&msg)
                    )));
                }
                (msg, None) => return Err(unexpected(&msg, "conn, dialed or shutdown")),
            }
        }
    }

    /// Tells dined the plug-in cannot go on (for its log; never a secret).
    /// The plug-in should exit after this.
    pub fn fatal(&self, message: &str) {
        let _ = self.shared.send(&FromPlugin::Fatal {
            message: clip(message),
        });
    }
}

fn kind(msg: &ToPlugin) -> &'static str {
    match msg {
        ToPlugin::Hello { .. } => "hello",
        ToPlugin::Start { .. } => "start",
        ToPlugin::Conn { .. } => "conn",
        ToPlugin::Dialed { .. } => "dialed",
        ToPlugin::Shutdown { .. } => "shutdown",
    }
}

fn unexpected(msg: &ToPlugin, wanted: &str) -> io::Error {
    invalid(format!(
        "dined sent a {} message where a {wanted} message belongs",
        kind(msg)
    ))
}

/// A reason or message cut to what dined keeps, on a character boundary.
fn clip(s: &str) -> String {
    let mut end = s.len().min(MAX_REASON);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// One client connection from the sandbox. Dropping it ends it: dined
/// logs the reason given to [`Session::end`], or "session over".
pub struct Session {
    /// dined's number for the connection.
    pub conn: u64,
    /// The client's connected socket.
    pub client: UnixStream,
    shared: Arc<Shared>,
    ended: AtomicBool,
}

impl Session {
    /// Asks dined to connect to `host:port`, one of the plug-in's
    /// upstreams, and returns the connected socket. dined refuses any
    /// other address; the error then says why.
    pub fn dial(&self, host: &str, port: u16) -> io::Result<TcpStream> {
        let dial = self.shared.next_dial.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut dials = lock(&self.shared.dials);
            if dials.closed {
                return Err(io::Error::other("the plug-in is no longer serving"));
            }
            dials.waiting.insert(dial, tx);
        }
        let asked = self.shared.send(&FromPlugin::Dial {
            dial,
            conn: self.conn,
            host: host.to_owned(),
            port,
        });
        let answer = asked.and_then(|()| match rx.recv_timeout(DIAL_WAIT) {
            Ok(answer) => answer,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "dined did not answer the dial",
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("the plug-in is no longer serving"))
            }
        });
        lock(&self.shared.dials).waiting.remove(&dial);
        answer
    }

    /// Tells dined how the session ended, for the audit log: a short line,
    /// never a secret. Only the first call counts.
    pub fn end(&self, reason: &str) {
        if !self.ended.swap(true, Ordering::SeqCst) {
            let _ = self.shared.send(&FromPlugin::End {
                conn: self.conn,
                reason: clip(reason),
            });
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.end("session over");
    }
}

/// Whether a client gave the placeholder, compared in constant time for
/// a given length. An empty placeholder matches nothing.
pub fn placeholder_ok(given: &[u8], placeholder: &str) -> bool {
    let want = placeholder.as_bytes();
    if want.is_empty() || given.len() != want.len() {
        return false;
    }
    let diff = given
        .iter()
        .zip(want)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    std::hint::black_box(diff) == 0
}

/// A lock, even one a panicking session thread held: the maps it guards
/// stay consistent between statements.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
