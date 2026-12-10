//! A real redis-server for the tests, and a small RESP client.

#![allow(dead_code)]

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The default user's password on the test server.
pub const ADMIN_PASS: &str = "admin-pass-3c9e71d0";
/// The ACL user a credential logs in as, and its password.
pub const AGENT_USER: &str = "agentuser";
pub const AGENT_PASS: &str = "agent-real-pass-8b2f45aa";
/// What the sandbox's client logs in with.
pub const PLACEHOLDER: &str = "dine-plugin-5d1e0c7b";

/// A redis-server on a free loopback port, with `requirepass` set and the
/// ACL user `AGENT_USER`, which may not run dangerous commands. Stopped
/// when dropped.
pub struct Redis {
    child: Child,
    pub port: u16,
    dir: PathBuf,
}

impl Redis {
    pub fn start() -> Redis {
        let mut log = String::new();
        // A port found free can be taken before redis-server binds it:
        // then it exits, and another port is tried.
        for _ in 0..5 {
            if let Some(redis) = Redis::try_start(&mut log) {
                return redis;
            }
        }
        panic!("redis-server did not start:\n{log}");
    }

    fn try_start(log: &mut String) -> Option<Redis> {
        let bin = std::env::var("DINE_TEST_REDIS_SERVER").unwrap_or_else(|_| "redis-server".into());
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("redis-{}-{port}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut child = Command::new(&bin)
            .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
            .arg("--dir")
            .arg(&dir)
            .args(["--save", "", "--appendonly", "no", "--daemonize", "no"])
            .args(["--requirepass", ADMIN_PASS])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| {
                panic!(
                    "these tests need a real redis-server and cannot run {bin:?}: {e}. \
                     Put redis-server on PATH or set DINE_TEST_REDIS_SERVER to one."
                )
            });
        // Ready once it says so; the rest of its output is drained.
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut ready = false;
        let mut line = String::new();
        while !ready && out.read_line(&mut line).unwrap_or(0) > 0 {
            ready = line.contains("Ready to accept connections");
            log.push_str(&line);
            line.clear();
        }
        let redis = Redis { child, port, dir };
        if !ready {
            return None;
        }
        std::thread::spawn(move || io::copy(&mut out, &mut io::sink()));
        let mut admin = Resp::new(TcpStream::connect(("127.0.0.1", port)).unwrap());
        assert_eq!(admin.cmd(&["AUTH", ADMIN_PASS]), Reply::Simple("OK".into()));
        let pass = format!(">{AGENT_PASS}");
        let acl = [
            "ACL",
            "SETUSER",
            AGENT_USER,
            "on",
            &pass,
            "~*",
            "&*",
            "+@all",
            "-@dangerous",
        ];
        assert_eq!(admin.cmd(&acl), Reply::Simple("OK".into()));
        Some(redis)
    }

    /// A client logged in as the default user, past the plug-in.
    pub fn admin(&self) -> Resp<TcpStream> {
        let mut c = Resp::new(TcpStream::connect(("127.0.0.1", self.port)).unwrap());
        assert_eq!(c.cmd(&["AUTH", ADMIN_PASS]), Reply::Simple("OK".into()));
        c
    }
}

impl Drop for Redis {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// One RESP2 or RESP3 reply.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Simple(String),
    Error(String),
    Int(i64),
    Bulk(Option<Vec<u8>>),
    Array(Vec<Reply>),
    Map(Vec<(Reply, Reply)>),
    Null,
    Other(String),
}

impl Reply {
    pub fn bulk(s: &str) -> Reply {
        Reply::Bulk(Some(s.as_bytes().to_vec()))
    }
    pub fn err(&self) -> &str {
        match self {
            Reply::Error(e) => e,
            other => panic!("not an error: {other:?}"),
        }
    }
}

/// Keeps every byte read through it.
pub struct Recorder<S> {
    inner: S,
    pub seen: Vec<u8>,
}

impl<S: Read> Read for Recorder<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.seen.extend_from_slice(&buf[..n]);
        Ok(n)
    }
}

/// A RESP client that keeps everything it received.
pub struct Resp<S: Read + Write> {
    write: S,
    read: BufReader<Recorder<S>>,
}

/// A second handle on a stream, for reading, that times out.
pub trait Clone2: Sized {
    fn clone2(&self) -> Self;
}
/// How long a read waits before a test fails instead of hanging.
const READ_WAIT: Duration = Duration::from_secs(20);
impl Clone2 for TcpStream {
    fn clone2(&self) -> Self {
        let c = self.try_clone().unwrap();
        c.set_read_timeout(Some(READ_WAIT)).unwrap();
        c
    }
}
impl Clone2 for UnixStream {
    fn clone2(&self) -> Self {
        let c = self.try_clone().unwrap();
        c.set_read_timeout(Some(READ_WAIT)).unwrap();
        c
    }
}

pub fn encode(args: &[&[u8]]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for a in args {
        out.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
        out.extend_from_slice(a);
        out.extend_from_slice(b"\r\n");
    }
    out
}

impl<S: Read + Write + Clone2> Resp<S> {
    pub fn new(s: S) -> Resp<S> {
        let read = BufReader::new(Recorder {
            inner: s.clone2(),
            seen: Vec::new(),
        });
        Resp { write: s, read }
    }

    pub fn send(&mut self, args: &[&[u8]]) {
        self.write.write_all(&encode(args)).unwrap();
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        self.write.write_all(bytes).unwrap();
    }

    pub fn cmd(&mut self, args: &[&str]) -> Reply {
        let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
        self.send(&args);
        self.reply()
    }

    pub fn cmd_bytes(&mut self, args: &[&[u8]]) -> Reply {
        self.send(args);
        self.reply()
    }

    pub fn reply(&mut self) -> Reply {
        self.try_reply()
            .expect("a reply, not the end of the connection")
    }

    /// The next reply, or `None` at the end of the connection.
    pub fn try_reply(&mut self) -> Option<Reply> {
        let mut line = Vec::new();
        if self.read.read_until(b'\n', &mut line).unwrap() == 0 {
            return None;
        }
        assert!(line.ends_with(b"\r\n"), "a reply line: {line:?}");
        let text = String::from_utf8(line[1..line.len() - 2].to_vec()).unwrap();
        Some(match line[0] {
            b'+' => Reply::Simple(text),
            b'-' => Reply::Error(text),
            b':' => Reply::Int(text.parse().unwrap()),
            b'_' => Reply::Null,
            b'$' => match text.parse::<i64>().unwrap() {
                -1 => Reply::Bulk(None),
                n => {
                    let mut buf = vec![0; n as usize + 2];
                    self.read.read_exact(&mut buf).unwrap();
                    buf.truncate(n as usize);
                    Reply::Bulk(Some(buf))
                }
            },
            b'*' | b'~' | b'>' => match text.parse::<i64>().unwrap() {
                -1 => Reply::Null,
                n => Reply::Array((0..n).map(|_| self.reply()).collect()),
            },
            b'%' => {
                let n: usize = text.parse().unwrap();
                Reply::Map((0..n).map(|_| (self.reply(), self.reply())).collect())
            }
            _ => Reply::Other(String::from_utf8_lossy(&line).into_owned()),
        })
    }

    /// Whether the other side closed the connection (after any replies
    /// still on the way, which are read and dropped).
    pub fn closed(&mut self) -> bool {
        let mut rest = Vec::new();
        self.read.read_to_end(&mut rest).is_ok()
    }

    /// Every byte received so far.
    pub fn received(&self) -> &[u8] {
        &self.read.get_ref().seen
    }
}

/// Whether `needle` occurs in `hay`.
pub fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}
