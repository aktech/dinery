//! The built dine-redis-plugin program, run as dined runs it: its socket
//! on fd 3, the test playing dined, a real redis-server upstream.

mod common;

use common::*;
use dine_cred_plugin::wire;
use dine_proto::cred_plugin::{CAP_DIAL, FromPlugin, ToPlugin};
use rustix::net::{AddressFamily, SocketFlags, SocketType, socketpair};
use std::collections::BTreeMap;
use std::io::Read;
use std::net::TcpStream;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Runs the plug-in with `sock` as its fd 3.
#[allow(unsafe_code)]
fn run_plugin(sock: OwnedFd) -> Child {
    use std::os::fd::{BorrowedFd, FromRawFd};
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_dine-redis-plugin"));
    cmd.stdin(Stdio::null()).stderr(Stdio::piped());
    let raw = sock.as_raw_fd();
    // SAFETY: the closure runs in the child between fork and exec and makes
    // only dup2 or fcntl, which are async-signal-safe. `raw` is open there
    // (inherited from `sock`, which outlives the spawn). The OwnedFd for fd
    // 3 is never dropped, so nothing closes it twice.
    unsafe {
        cmd.pre_exec(move || {
            let mut three = std::mem::ManuallyDrop::new(OwnedFd::from_raw_fd(3));
            match raw {
                3 => rustix::io::fcntl_setfd(&*three, rustix::io::FdFlags::empty())?,
                _ => rustix::io::dup2(BorrowedFd::borrow_raw(raw), &mut three)?,
            }
            Ok(())
        });
    }
    let child = cmd.spawn().unwrap();
    drop(sock);
    child
}

fn recv(dined: &OwnedFd) -> FromPlugin {
    let (msg, fd) = wire::recv::<FromPlugin>(dined).unwrap().expect("a message");
    assert!(fd.is_none());
    msg
}

/// Starts the plug-in for a credential with these fields; returns dined's
/// end of its socket once it answered hello.
fn start_plugin(fields: BTreeMap<String, String>) -> (OwnedFd, Child) {
    let (dined, theirs) = socketpair(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    let child = run_plugin(theirs);
    let hello = ToPlugin::Hello {
        versions: vec![1],
        capabilities: vec![CAP_DIAL.into()],
    };
    wire::send(&dined, &hello, None).unwrap();
    assert!(matches!(recv(&dined), FromPlugin::Hello { version: 1, .. }));
    let start = ToPlugin::Start {
        credential: "cache".into(),
        sandbox: "dine-test".into(),
        placeholder: PLACEHOLDER.into(),
        fields,
        secrets: BTreeMap::from([("password".to_string(), AGENT_PASS.to_string())]),
    };
    wire::send(&dined, &start, None).unwrap();
    (dined, child)
}

/// Waits for the plug-in to exit; returns whether it succeeded and what it
/// printed.
fn finish(mut child: Child) -> (bool, String) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the plug-in did not exit");
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    (status.success(), stderr)
}

#[test]
fn the_plugin_serves_a_session_through_dined() {
    let redis = Redis::start();
    let fields = BTreeMap::from([
        ("host".to_string(), "127.0.0.1".to_string()),
        ("port".to_string(), redis.port.to_string()),
        ("user".to_string(), AGENT_USER.to_string()),
    ]);
    let (dined, child) = start_plugin(fields);
    assert_eq!(recv(&dined), FromPlugin::Ready);

    let (client, theirs) = UnixStream::pair().unwrap();
    wire::send(&dined, &ToPlugin::Conn { conn: 1 }, Some(theirs.as_fd())).unwrap();
    drop(theirs);
    let mut c = Resp::new(client);
    c.send(&[b"AUTH", PLACEHOLDER.as_bytes()]);
    let FromPlugin::Dial {
        dial,
        conn: 1,
        host,
        port,
    } = recv(&dined)
    else {
        panic!("a dial for connection 1");
    };
    assert_eq!((host.as_str(), port), ("127.0.0.1", redis.port));
    let upstream = TcpStream::connect((host.as_str(), port)).unwrap();
    let dialed = ToPlugin::Dialed { dial, error: None };
    wire::send(&dined, &dialed, Some(upstream.as_fd())).unwrap();
    drop(upstream);

    assert_eq!(c.reply(), Reply::Simple("OK".into()));
    assert_eq!(c.cmd(&["ACL", "WHOAMI"]), Reply::bulk(AGENT_USER));
    assert_eq!(c.cmd(&["SET", "k", "v"]), Reply::Simple("OK".into()));
    assert_eq!(c.cmd(&["GET", "k"]), Reply::bulk("v"));
    assert!(
        c.cmd(&["CONFIG", "GET", "requirepass"])
            .err()
            .contains("dine:")
    );
    assert!(c.closed());
    assert_eq!(
        recv(&dined),
        FromPlugin::End {
            conn: 1,
            reason: "refused CONFIG".into()
        }
    );
    assert!(!contains(c.received(), AGENT_PASS));

    let shutdown = ToPlugin::Shutdown {
        reason: "test over".into(),
    };
    wire::send(&dined, &shutdown, None).unwrap();
    let (ok, stderr) = finish(child);
    assert!(ok, "the plug-in failed: {stderr}");
    assert!(!stderr.contains(AGENT_PASS));
}

#[test]
fn a_credential_it_cannot_use_is_fatal() {
    let fields = BTreeMap::from([("host".to_string(), "127.0.0.1".to_string())]);
    let (dined, child) = start_plugin(fields);
    let FromPlugin::Fatal { message } = recv(&dined) else {
        panic!("a fatal message");
    };
    assert!(message.contains("port"), "{message}");
    let (ok, stderr) = finish(child);
    assert!(!ok);
    assert!(!stderr.contains(AGENT_PASS));
}

/// redis-cli: `DINE_TEST_REDIS_CLI`, else the one next to
/// `DINE_TEST_REDIS_SERVER`, else the one on PATH.
fn redis_cli() -> std::path::PathBuf {
    if let Ok(cli) = std::env::var("DINE_TEST_REDIS_CLI") {
        return cli.into();
    }
    if let Ok(server) = std::env::var("DINE_TEST_REDIS_SERVER") {
        let cli = std::path::Path::new(&server).with_file_name("redis-cli");
        if cli.exists() {
            return cli;
        }
    }
    "redis-cli".into()
}

/// Plays dined for every connection to `path`: hands each to the plug-in
/// and connects its dials to `port` on the loopback. Returns the end
/// reasons as they come.
fn dined_for_clients(
    dined: OwnedFd,
    path: std::path::PathBuf,
    port: u16,
) -> std::sync::mpsc::Receiver<String> {
    let dined = std::sync::Arc::new(dined);
    let listener = std::os::unix::net::UnixListener::bind(path).unwrap();
    let sender = dined.clone();
    std::thread::spawn(move || {
        for (conn, client) in (1..).zip(listener.incoming()) {
            let client = client.unwrap();
            let msg = ToPlugin::Conn { conn };
            if wire::send(&*sender, &msg, Some(client.as_fd())).is_err() {
                return;
            }
        }
    });
    let (ends, reasons) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(Some((msg, _))) = wire::recv::<FromPlugin>(&*dined) {
            match msg {
                FromPlugin::Dial { dial, .. } => {
                    let up = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    let answer = ToPlugin::Dialed { dial, error: None };
                    wire::send(&*dined, &answer, Some(up.as_fd())).unwrap();
                }
                FromPlugin::End { reason, .. } => {
                    let _ = ends.send(reason);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    });
    reasons
}

#[test]
fn redis_cli_works_through_the_plugin() {
    let redis = Redis::start();
    let fields = BTreeMap::from([
        ("host".to_string(), "127.0.0.1".to_string()),
        ("port".to_string(), redis.port.to_string()),
        ("user".to_string(), AGENT_USER.to_string()),
    ]);
    let (dined, child) = start_plugin(fields);
    assert_eq!(recv(&dined), FromPlugin::Ready);
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("redis-cli-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let reasons = dined_for_clients(dined, path.clone(), redis.port);
    let cli = |pass: &str, args: &[&str]| {
        let out = Command::new(redis_cli())
            .arg("-s")
            .arg(&path)
            .args(["--user", "agent", "--pass", pass, "--no-auth-warning"])
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("cannot run redis-cli ({e}); set DINE_TEST_REDIS_CLI"));
        let all = [out.stdout, out.stderr].concat();
        assert!(!contains(&all, AGENT_PASS));
        String::from_utf8(all).unwrap().trim().to_string()
    };
    assert_eq!(cli(PLACEHOLDER, &["ACL", "WHOAMI"]), AGENT_USER);
    assert_eq!(cli(PLACEHOLDER, &["SET", "k", "hello"]), "OK");
    assert_eq!(cli(PLACEHOLDER, &["-3", "GET", "k"]), "hello");
    let refused = cli(PLACEHOLDER, &["CONFIG", "GET", "requirepass"]);
    assert!(refused.contains("dine: CONFIG is not allowed"), "{refused}");
    let wrong = cli("not-the-placeholder", &["GET", "k"]);
    assert!(wrong.contains("WRONGPASS"), "{wrong}");
    let mut seen = Vec::new();
    while seen.len() < 5 {
        seen.push(reasons.recv_timeout(Duration::from_secs(10)).unwrap());
    }
    assert!(seen.contains(&"refused CONFIG".to_string()), "{seen:?}");
    assert!(seen.contains(&"wrong placeholder".to_string()), "{seen:?}");
    let mut child = child;
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&path);
}
