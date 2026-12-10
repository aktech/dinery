//! The reference plug-in: Redis. A client in the sandbox logs in with the
//! placeholder (`AUTH <placeholder>`, `AUTH <any user> <placeholder>` or
//! `HELLO <version> AUTH <any user> <placeholder>`); the plug-in then has
//! dined connect it to the server, logs in there as the credential's user
//! with the real password, selects the credential's database, and relays.
//!
//! Before the login only `AUTH`, `HELLO` with `AUTH`, `PING` and `QUIT`
//! are answered, by the plug-in itself. After it, each command the client
//! sends is read (its first two elements in full when short, six for
//! COPY, the rest streamed) and those that would reach past the credential
//! are refused: another login, a reset, another database, scripts and
//! functions (which run commands the plug-in never sees), other clients,
//! the server's configuration, ACLs, replication and the like (see
//! `verdict`). Replies are not parsed, so a refusal cannot be slotted in
//! between them: it ends the session, and replies to commands pipelined
//! before it may be cut short.
//! The server's user should still be one that cannot run dangerous
//! commands; this is a second layer.
//!
//! The upstream is plain TCP: TLS is not supported yet.

use crate::{Start, placeholder_ok};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The longest `*N` or `$len` line a client sends.
const MAX_LINE: u64 = 32;
/// An element up to this long is read in full when it may decide whether
/// a command passes; a longer one is streamed.
const SHORT: usize = 1024;
/// The most elements a command has (Redis's own limit).
const MAX_ARGS: usize = 1024 * 1024;
/// The longest element (Redis's default `proto-max-bulk-len`).
const MAX_BULK: usize = 512 << 20;
/// The most elements of a command before the login.
const MAX_ARGS_BEFORE_LOGIN: usize = 8;
/// The longest server reply line read during the login.
const MAX_REPLY_LINE: usize = 1024;
const BUF: usize = 64 * 1024;

const NOAUTH: &[u8] = b"-NOAUTH Authentication required.\r\n";
const NOAUTH_HELLO: &[u8] = b"-NOAUTH HELLO must be called with the client already authenticated, otherwise the HELLO <proto> AUTH <user> <pass> option can be used to authenticate the client and select the RESP protocol version at the same time\r\n";
const WRONGPASS: &[u8] = b"-WRONGPASS invalid username-password pair or user is disabled.\r\n";
const LOGIN_REFUSED: &[u8] = b"-ERR dine: the server refused the plug-in's login\r\n";
const UNREACHABLE: &[u8] = b"-ERR dine: the plug-in could not reach the server\r\n";
const INLINE: &[u8] =
    b"-ERR dine: only commands sent as RESP arrays pass through dine's redis plug-in\r\n";

/// A Redis credential: where the server is and how to log in there.
pub struct Config {
    host: String,
    port: u16,
    user: Option<String>,
    db: Option<u32>,
    password: String,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("db", &self.db)
            .finish_non_exhaustive()
    }
}

impl Config {
    /// Reads the credential's fields: `host`, `port`, `user` (optional),
    /// `db` (optional) and the secret `password`.
    pub fn from_start(start: &Start) -> Result<Config, String> {
        let field = |name: &str| start.fields.get(name).filter(|v| !v.is_empty());
        let host = field("host").ok_or("the credential has no host")?.clone();
        let port = field("port")
            .and_then(|p| p.parse::<u16>().ok())
            .filter(|p| *p > 0)
            .ok_or("the credential's port is not a port number")?;
        let db = match field("db") {
            None => None,
            Some(db) => Some(
                db.parse::<u32>()
                    .map_err(|_| "the credential's db is not a database number")?,
            ),
        };
        let password = start
            .secrets
            .get("password")
            .filter(|p| !p.is_empty())
            .ok_or("the credential has no password")?
            .clone();
        Ok(Config {
            host,
            port,
            user: field("user").cloned(),
            db,
            password,
        })
    }
}

/// Serves one client: the login, then the relay. Returns how it ended, a
/// short line for the audit log. `dial` connects to the server (in a
/// plug-in, [`crate::Session::dial`]). The client's socket is shut down
/// when it returns.
pub fn session(
    client: &UnixStream,
    config: &Config,
    placeholder: &str,
    dial: impl FnOnce(&str, u16) -> io::Result<TcpStream>,
) -> String {
    let reason = login_and_relay(client, config, placeholder, dial);
    let _ = client.shutdown(Shutdown::Both);
    reason
}

/// Why reading or relaying the client's commands stopped.
enum Stop {
    ClientClosed,
    ServerClosed,
    /// A command that is not allowed, by name.
    Refused(&'static str),
    /// A command that is not RESP: the error for the client.
    Malformed(&'static [u8]),
}

impl From<io::Error> for Stop {
    fn from(_: io::Error) -> Stop {
        Stop::ClientClosed
    }
}

fn login_and_relay(
    client: &UnixStream,
    config: &Config,
    placeholder: &str,
    dial: impl FnOnce(&str, u16) -> io::Result<TcpStream>,
) -> String {
    let mut reader = BufReader::with_capacity(BUF, client);
    let mut out = client;
    let hello = loop {
        let cmd = match read_whole_command(&mut reader) {
            Ok(cmd) => cmd,
            Err(stop) => return stopped_before_login(out, stop),
        };
        let name = cmd[0].to_ascii_uppercase();
        let reply: &[u8] = match (name.as_slice(), cmd.len()) {
            (b"PING", 1) => b"+PONG\r\n",
            (b"PING", 2) => {
                let _ = out.write_all(&bulk(&cmd[1]));
                continue;
            }
            (b"PING", _) => b"-ERR wrong number of arguments for 'ping' command\r\n",
            (b"QUIT", _) => {
                let _ = out.write_all(b"+OK\r\n");
                return "client quit".into();
            }
            (b"AUTH", 2 | 3) => {
                if !placeholder_ok(&cmd[cmd.len() - 1], placeholder) {
                    let _ = out.write_all(WRONGPASS);
                    return "wrong placeholder".into();
                }
                break None;
            }
            (b"AUTH", _) => b"-ERR syntax error\r\n",
            (b"HELLO", _) => match parse_hello(&cmd) {
                Err(e) => e,
                Ok(None) => NOAUTH_HELLO,
                Ok(Some((given, hello))) => {
                    if !placeholder_ok(given, placeholder) {
                        let _ = out.write_all(WRONGPASS);
                        return "wrong placeholder".into();
                    }
                    break Some(hello.iter().map(|a| a.to_vec()).collect::<Vec<_>>());
                }
            },
            _ => NOAUTH,
        };
        if out.write_all(reply).is_err() {
            return "client closed".into();
        }
    };
    let upstream = match dial(&config.host, config.port) {
        Ok(up) => up,
        Err(e) => {
            let _ = out.write_all(UNREACHABLE);
            return format!("could not reach the server: {e}");
        }
    };
    if let Err(why) = log_in(&upstream, config) {
        let _ = out.write_all(LOGIN_REFUSED);
        return why;
    }
    // The reply to the client's login: ours to AUTH, the server's to HELLO.
    let sent = match hello {
        None => out.write_all(b"+OK\r\n"),
        Some(hello) => {
            let hello: Vec<&[u8]> = hello.iter().map(Vec::as_slice).collect();
            (&upstream).write_all(&encode(&hello))
        }
    };
    if sent.is_err() {
        return "client closed".into();
    }
    relay(reader, client, &upstream, config.db.unwrap_or(0))
}

fn stopped_before_login(mut out: &UnixStream, stop: Stop) -> String {
    match stop {
        Stop::Malformed(e) => {
            let _ = out.write_all(e);
            match e == INLINE {
                true => "inline command".into(),
                false => "protocol error".into(),
            }
        }
        _ => "client closed".into(),
    }
}

/// `HELLO <version> [AUTH <user> <pass>] [SETNAME <name>]`: the password
/// given and the `HELLO` to send the server in its place (without `AUTH`),
/// or `None` without `AUTH`.
type Hello<'a> = Option<(&'a [u8], Vec<&'a [u8]>)>;

fn parse_hello(cmd: &[Vec<u8>]) -> Result<Hello<'_>, &'static [u8]> {
    let mut given = None;
    let mut hello: Vec<&[u8]> = cmd.iter().take(2).map(|a| a.as_slice()).collect();
    let mut i = 2;
    while i < cmd.len() {
        let opt = cmd[i].to_ascii_uppercase();
        if opt == b"AUTH" && i + 2 < cmd.len() {
            given = Some(cmd[i + 2].as_slice());
            i += 3;
        } else if opt == b"SETNAME" && i + 1 < cmd.len() {
            hello.extend([cmd[i].as_slice(), cmd[i + 1].as_slice()]);
            i += 2;
        } else {
            return Err(b"-ERR Syntax error in HELLO option\r\n");
        }
    }
    Ok(given.map(|g| (g, hello)))
}

/// Logs in to the server as the credential's user and selects its
/// database. The error is for the audit log and holds nothing the server
/// said.
fn log_in(upstream: &TcpStream, config: &Config) -> Result<(), String> {
    let password = config.password.as_bytes();
    let auth = match &config.user {
        Some(user) => encode(&[b"AUTH", user.as_bytes(), password]),
        None => encode(&[b"AUTH", password]),
    };
    let mut up = upstream;
    up.write_all(&auth)
        .map_err(|_| "the server closed the connection during the login")?;
    if reply_line(upstream)? != b"+OK\r\n" {
        return Err("the server refused the login".into());
    }
    if let Some(db) = config.db {
        up.write_all(&encode(&[b"SELECT", db.to_string().as_bytes()]))
            .map_err(|_| "the server closed the connection during the login")?;
        if reply_line(upstream)? != b"+OK\r\n" {
            return Err(format!("the server refused SELECT {db}"));
        }
    }
    Ok(())
}

/// One reply line, read a byte at a time so nothing after it is taken.
fn reply_line(mut upstream: &TcpStream) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    let mut byte = [0u8];
    while !line.ends_with(b"\n") {
        match upstream.read(&mut byte) {
            Ok(1) if line.len() < MAX_REPLY_LINE => line.push(byte[0]),
            Ok(1) => return Err("the server's reply to the login is too long".into()),
            _ => return Err("the server closed the connection during the login".into()),
        }
    }
    Ok(line)
}

/// After the login: commands from the client go to the server, checked,
/// and everything the server sends goes to the client as it is.
fn relay(
    reader: BufReader<&UnixStream>,
    client: &UnixStream,
    upstream: &TcpStream,
    db: u32,
) -> String {
    let server_closed = AtomicBool::new(false);
    // Whether a refusal ended the relay. Held while a piece of a reply goes
    // to the client, so a refusal never lands inside one piece.
    let refused = Mutex::new(false);
    let lock = || refused.lock().unwrap_or_else(|e| e.into_inner());
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut buf = vec![0u8; BUF];
            let mut up = upstream;
            loop {
                let n = match up.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let refused = lock();
                if *refused || (&*client).write_all(&buf[..n]).is_err() {
                    break;
                }
            }
            if !*lock() {
                server_closed.store(true, Ordering::SeqCst);
                // Wakes the other direction, waiting on the client.
                let _ = client.shutdown(Shutdown::Both);
            }
        });
        let stop = forward(reader, upstream, db);
        let refusal = match stop {
            Stop::ClientClosed | Stop::ServerClosed => {
                let reason = match stop {
                    Stop::ServerClosed => "server closed",
                    _ if server_closed.load(Ordering::SeqCst) => "server closed",
                    _ => "client closed",
                };
                // The client may still wait for replies: the server sends
                // them and closes.
                let _ = upstream.shutdown(Shutdown::Write);
                return reason.to_string();
            }
            Stop::Refused(name) => (
                format!("-ERR dine: {name} is not allowed through dine's redis plug-in\r\n")
                    .into_bytes(),
                format!("refused {name}"),
            ),
            Stop::Malformed(e) => (
                e.to_vec(),
                match e == INLINE {
                    true => "inline command".into(),
                    false => "protocol error".into(),
                },
            ),
        };
        {
            let mut refused = lock();
            *refused = true;
            let _ = (&*client).write_all(&refusal.0);
            let _ = client.shutdown(Shutdown::Both);
        }
        let _ = upstream.shutdown(Shutdown::Both);
        refusal.1
    })
}

/// Sends the client's commands on to the server, until one is refused or
/// either side closes.
fn forward(mut reader: BufReader<&UnixStream>, upstream: &TcpStream, db: u32) -> Stop {
    let mut up = BufWriter::with_capacity(BUF, upstream);
    loop {
        if reader.buffer().is_empty() && up.flush().is_err() {
            return Stop::ServerClosed;
        }
        match forward_one(&mut reader, &mut up, db) {
            Ok(()) => {}
            Err(Stop::ServerClosed) => return Stop::ServerClosed,
            Err(stop) => {
                // What was checked before goes out; a refused command never.
                let _ = up.flush();
                return stop;
            }
        }
    }
}

/// An element of a command, as read to decide on it.
enum Arg {
    Short(Vec<u8>),
    /// Longer than [`SHORT`]: its `$len` line and length, the bytes not
    /// yet read.
    Long(Vec<u8>, usize),
}

fn forward_one(
    reader: &mut BufReader<&UnixStream>,
    up: &mut BufWriter<&TcpStream>,
    db: u32,
) -> Result<(), Stop> {
    let header = read_line(reader)?.ok_or(Stop::ClientClosed)?;
    let n = count(&header, b'*', MAX_ARGS)?;
    let mut checked = header;
    let mut args = Vec::new();
    while args.len() < n.min(in_full(&args)) {
        let line = read_line(reader)?.ok_or(Stop::ClientClosed)?;
        let len = count(&line, b'$', MAX_BULK)?;
        if len > SHORT {
            args.push(Arg::Long(line, len));
            break;
        }
        let data = read_element(reader, len)?;
        checked.extend_from_slice(&line);
        checked.extend_from_slice(&data);
        checked.extend_from_slice(b"\r\n");
        args.push(Arg::Short(data));
    }
    if let Some(name) = verdict(n, &args, db) {
        return Err(Stop::Refused(name));
    }
    let to_server = |r: io::Result<()>| r.map_err(|_| Stop::ServerClosed);
    to_server(up.write_all(&checked))?;
    let mut done = args.len();
    if let Some(Arg::Long(line, len)) = args.pop() {
        to_server(up.write_all(&line))?;
        stream_element(reader, up, len)?;
    }
    while done < n {
        let line = read_line(reader)?.ok_or(Stop::ClientClosed)?;
        let len = count(&line, b'$', MAX_BULK)?;
        to_server(up.write_all(&line))?;
        stream_element(reader, up, len)?;
        done += 1;
    }
    Ok(())
}

/// How many of a command's elements are read to decide on it, given the
/// ones read so far: two, or all of a COPY's, which has at most
/// [`COPY_ARGS`] (`COPY <src> <dst> [DB <n>] [REPLACE]`).
fn in_full(args: &[Arg]) -> usize {
    match args.first() {
        Some(Arg::Short(name)) if name.eq_ignore_ascii_case(b"COPY") => COPY_ARGS,
        _ => 2,
    }
}

const COPY_ARGS: usize = 6;

/// The name of the command if it is refused. `args` are its first
/// elements, as far as they were read (see [`in_full`]).
fn verdict(n: usize, args: &[Arg], db: u32) -> Option<&'static str> {
    let Some(Arg::Short(name)) = args.first() else {
        return None;
    };
    let second = match args.get(1) {
        Some(Arg::Short(a)) => Some(a.as_slice()),
        _ => None,
    };
    let name = name.to_ascii_uppercase();
    const ALWAYS: &[&str] = &[
        "AUTH",
        "RESET",
        "CONFIG",
        "MIGRATE",
        "REPLICAOF",
        "SLAVEOF",
        "SYNC",
        "PSYNC",
        "MONITOR",
        "MODULE",
        "DEBUG",
        "FAILOVER",
        "SHUTDOWN",
        // A script or function runs commands the plug-in never sees, such
        // as SELECT of another database or MIGRATE.
        "EVAL",
        "EVALSHA",
        "EVAL_RO",
        "EVALSHA_RO",
        "FCALL",
        "FCALL_RO",
        "FUNCTION",
        "SCRIPT",
        // These reach another database.
        "SWAPDB",
        "MOVE",
    ];
    if let Some(refused) = ALWAYS.iter().find(|c| c.as_bytes() == name) {
        return Some(refused);
    }
    let one_of =
        |a: &[u8], list: &[&str]| list.iter().any(|s| a.eq_ignore_ascii_case(s.as_bytes()));
    let (allowed, refused) = match name.as_slice() {
        // A plain HELLO only picks the protocol version.
        b"HELLO" => (n <= 2, "HELLO"),
        b"SELECT" => (
            n == 2 && second.is_some_and(|a| a == db.to_string().as_bytes()),
            "SELECT",
        ),
        b"ACL" => (
            n == 2 && second.is_some_and(|a| one_of(a, &["WHOAMI"])),
            "ACL",
        ),
        // Only what touches the session's own connection: other subcommands
        // list, kill, pause or redirect to other clients.
        b"CLIENT" => (second.is_some_and(|a| one_of(a, CLIENT_OWN)), "CLIENT"),
        // COPY ... DB <n> writes to another database. Redis takes options
        // in any number, so a COPY longer than its longest form, or with an
        // element too long to read, could hide a DB: it is refused too.
        b"COPY" => (
            n <= COPY_ARGS
                && args
                    .iter()
                    .enumerate()
                    .all(|(i, a)| matches!(a, Arg::Short(a) if i < 3 || !one_of(a, &["DB"]))),
            "COPY",
        ),
        _ => return None,
    };
    (!allowed).then_some(refused)
}

/// The CLIENT subcommands that pass.
const CLIENT_OWN: &[&str] = &[
    "SETNAME", "GETNAME", "ID", "INFO", "SETINFO", "NO-EVICT", "NO-TOUCH", "REPLY",
];

/// A whole command of short elements, as sent before the login.
fn read_whole_command(reader: &mut BufReader<&UnixStream>) -> Result<Vec<Vec<u8>>, Stop> {
    let header = read_line(reader)?.ok_or(Stop::ClientClosed)?;
    let n = count(&header, b'*', MAX_ARGS_BEFORE_LOGIN)?;
    if n == 0 {
        return Err(Stop::Malformed(
            b"-ERR dine: Protocol error: an empty command\r\n",
        ));
    }
    let mut cmd = Vec::with_capacity(n);
    for _ in 0..n {
        let line = read_line(reader)?.ok_or(Stop::ClientClosed)?;
        let len = count(&line, b'$', SHORT)?;
        cmd.push(read_element(reader, len)?);
    }
    Ok(cmd)
}

/// A `*N` or `$len` line, `\r\n` included; `None` at the end of input.
fn read_line(reader: &mut BufReader<&UnixStream>) -> Result<Option<Vec<u8>>, Stop> {
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(MAX_LINE)
        .read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Ok(None);
    }
    if !line.ends_with(b"\r\n") {
        return Err(match line[0] {
            b'*' | b'$' => {
                Stop::Malformed(b"-ERR dine: Protocol error: a length line is not ended\r\n")
            }
            _ => Stop::Malformed(INLINE),
        });
    }
    Ok(Some(line))
}

/// The number in a `*N` or `$len` line, at most `max`.
fn count(line: &[u8], kind: u8, max: usize) -> Result<usize, Stop> {
    if line[0] != kind {
        return Err(Stop::Malformed(match kind {
            b'*' => INLINE,
            _ => b"-ERR dine: Protocol error: a command's elements must be bulk strings\r\n",
        }));
    }
    let digits = &line[1..line.len() - 2];
    std::str::from_utf8(digits)
        .ok()
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse::<usize>().ok())
        .filter(|n| *n <= max)
        .ok_or(Stop::Malformed(
            b"-ERR dine: Protocol error: a length out of range\r\n",
        ))
}

/// An element's `len` bytes, and the `\r\n` after them.
fn read_element(reader: &mut BufReader<&UnixStream>, len: usize) -> Result<Vec<u8>, Stop> {
    let mut data = vec![0u8; len + 2];
    reader.read_exact(&mut data)?;
    end_of_element(&data[len..])?;
    data.truncate(len);
    Ok(data)
}

/// Copies an element's `len` bytes and the `\r\n` after them to the server.
fn stream_element(
    reader: &mut BufReader<&UnixStream>,
    up: &mut BufWriter<&TcpStream>,
    len: usize,
) -> Result<(), Stop> {
    let mut left = len;
    while left > 0 {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Err(Stop::ClientClosed);
        }
        let n = chunk.len().min(left);
        up.write_all(&chunk[..n]).map_err(|_| Stop::ServerClosed)?;
        reader.consume(n);
        left -= n;
    }
    let mut end = [0u8; 2];
    reader.read_exact(&mut end)?;
    end_of_element(&end)?;
    up.write_all(&end).map_err(|_| Stop::ServerClosed)
}

fn end_of_element(end: &[u8]) -> Result<(), Stop> {
    match end == b"\r\n" {
        true => Ok(()),
        false => Err(Stop::Malformed(
            b"-ERR dine: Protocol error: an element is not followed by CRLF\r\n",
        )),
    }
}

/// A command as RESP: an array of bulk strings.
fn encode(args: &[&[u8]]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(&bulk(a));
    }
    out
}

fn bulk(data: &[u8]) -> Vec<u8> {
    let mut out = format!("${}\r\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use dine_proto::cred_plugin::Manifest;
    use std::collections::BTreeMap;

    #[test]
    fn the_shipped_manifest_reads() {
        let m = Manifest::parse(include_bytes!("../../../plugins/redis/dine-plugin.json")).unwrap();
        assert_eq!(
            (m.name.as_str(), m.exec.as_str()),
            ("redis", "dine-redis-plugin")
        );
        assert!(m.field("password").unwrap().secret);
        assert!(!m.field("user").unwrap().required && !m.field("db").unwrap().required);
    }

    fn start(fields: &[(&str, &str)], password: Option<&str>) -> Start {
        Start {
            credential: "cache".into(),
            sandbox: "dine-test".into(),
            placeholder: "p".into(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            secrets: password
                .map(|p| BTreeMap::from([("password".to_string(), p.to_string())]))
                .unwrap_or_default(),
        }
    }

    #[test]
    fn a_credential_needs_a_host_a_numeric_port_and_a_password() {
        let ok = [("host", "h"), ("port", "6379")];
        let c = Config::from_start(&start(&ok, Some("pw-123"))).unwrap();
        assert_eq!((c.port, c.user.as_deref(), c.db), (6379, None, None));
        assert!(!format!("{c:?}").contains("pw-123"));
        assert!(Config::from_start(&start(&ok, None)).is_err());
        assert!(Config::from_start(&start(&[("port", "1")], Some("p"))).is_err());
        for port in ["", "0", "x", "70000"] {
            assert!(
                Config::from_start(&start(&[("host", "h"), ("port", port)], Some("p"))).is_err()
            );
        }
        let full = [("host", "h"), ("port", "1"), ("user", "u"), ("db", "3")];
        let c = Config::from_start(&start(&full, Some("p"))).unwrap();
        assert_eq!((c.user.as_deref(), c.db), (Some("u"), Some(3)));
        let bad_db = [("host", "h"), ("port", "1"), ("db", "-1")];
        assert!(Config::from_start(&start(&bad_db, Some("p"))).is_err());
    }
}
