//! The credential plug-in host (`dine::cred_plugin`) with a stand-in
//! plug-in, a Python script speaking the wire protocol: installing copies
//! the plug-in's folder and pins its contents; a granted credential's
//! plug-in gets its secret on its socket only, never in its arguments or
//! environment; each sandbox connection is handed to it and audited; it
//! reaches only its manifest's upstreams, through dined; a plug-in that
//! writes its secret toward the sandbox is cut off; and revoking the grant
//! or removing the plug-in kills it with its sessions at once.
//!
//! The plug-in runs confined (`dine::confine`): on a machine without
//! Landlock set DINE_TEST_NO_LANDLOCK to run these.

use dine::cred_plugin::{Grant, Host, Install, Session, Store};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SECRET: &str = "real-plugin-secret-5d1c9e77";

/// The stand-in plug-in. What it does with a connection is its
/// credential's field `mode`: `echo` answers each read with `echo:` and
/// it; `leak` writes its secret to the client; `dial` reads `host port`
/// from the client, asks dined for that connection and relays one
/// exchange; `self` writes its own arguments and environment; `crash`
/// writes its pid and exits; `stay` writes its pid and runs on until
/// killed.
const FAKE: &str = r#"#!/usr/bin/env python3
import json, os, socket, sys, threading, time
s = socket.socket(fileno=3)
lock = threading.Lock()
def send(m):
    with lock:
        s.send(json.dumps(m).encode())
def recv():
    msg, fds, _, _ = socket.recv_fds(s, 65536, 1)
    if not msg:
        sys.exit(0)
    return json.loads(msg), fds
hello, _ = recv()
version = 2 if os.path.exists(os.path.join(os.path.dirname(__file__), "wrong-version")) else 1
send({"type": "hello", "version": version, "capabilities": ["dial"]})
start, _ = recv()
mode = start["fields"].get("mode", "echo")
secret = start["secrets"]["password"]
sys.stderr.write("started for " + start["credential"] + " with " + secret + "\n")
sys.stderr.flush()
send({"type": "ready"})
dials = {}
next_dial = [0]
def dial(conn, host, port):
    next_dial[0] += 1
    d = next_dial[0]
    ev = threading.Event()
    dials[d] = [ev, None]
    send({"type": "dial", "dial": d, "conn": conn, "host": host, "port": port})
    ev.wait(10)
    return dials.pop(d)[1]
def handle(conn, fd):
    c = socket.socket(fileno=fd)
    if mode == "echo":
        while True:
            data = c.recv(65536)
            if not data:
                break
            c.sendall(b"echo:" + data)
    elif mode == "leak":
        c.sendall(b"your login is " + secret.encode() + b"\n")
        c.recv(10)
    elif mode == "slowleak":
        # Half the secret, a pause past dined's hold, then the rest.
        half = len(secret) // 2
        c.sendall(b"a" * 100 + secret[:half].encode())
        time.sleep(0.4)
        c.sendall(secret[half:].encode() + b"\n")
        c.recv(10)
    elif mode == "baddial":
        send({"type": "dial", "dial": 1, "conn": 999999, "host": "127.0.0.1", "port": 1})
        c.recv(10)
    elif mode == "badmsg":
        send({"type": "x-" + secret})
        c.recv(10)
    elif mode == "self":
        c.sendall(json.dumps({"argv": sys.argv, "env": dict(os.environ)}).encode())
    elif mode == "dial":
        line = b""
        while not line.endswith(b"\n"):
            b = c.recv(1)
            if not b:
                break
            line += b
        host, port = line.decode().split()
        m, fds = dial(conn, host, int(port))
        if m.get("error"):
            c.sendall(b"refused: " + m["error"].encode())
        else:
            u = socket.socket(fileno=fds[0])
            u.sendall(b"hi")
            c.sendall(b"up:" + u.recv(100))
            u.close()
    if mode in ("crash", "stay"):
        c.sendall(b"pid:" + str(os.getpid()).encode())
    send({"type": "end", "conn": conn, "reason": "done " + mode})
    c.close()
    if mode == "crash":
        os._exit(3)
while True:
    m, fds = recv()
    if m["type"] == "conn":
        threading.Thread(target=handle, args=(m["conn"], fds[0]), daemon=True).start()
    elif m["type"] == "dialed":
        dials[m["dial"]][1] = (m, fds)
        dials[m["dial"]][0].set()
    elif m["type"] == "shutdown":
        sys.exit(0)
"#;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "dine-cplug-{name}-{}-{}",
        std::process::id(),
        crate::common::unique()
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A plug-in folder: the stand-in and its manifest.
fn plugin_src(name: &str, port: u16, upstreams: &[String]) -> PathBuf {
    let d = temp(&format!("src-{name}"));
    std::fs::write(d.join("fake.py"), FAKE).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(d.join("fake.py"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let m = serde_json::json!({
        "manifest": 1,
        "name": name,
        "protocol": "fake",
        "exec": "fake.py",
        "port": port,
        "fields": [{"name": "mode"}, {"name": "password", "secret": true}],
        "upstreams": upstreams,
        "env": "FAKE_URL",
        "url": "fake://{placeholder}@127.0.0.1:{port}"
    });
    std::fs::write(d.join("dine-plugin.json"), m.to_string()).unwrap();
    d
}

struct Rig {
    host: std::sync::Arc<Host>,
    sessions: tokio::sync::mpsc::UnboundedReceiver<Session>,
    store: Store,
    _dir: PathBuf,
}

fn rig() -> Rig {
    let dir = temp("store");
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let host = std::sync::Arc::new(Host::new(Box::new(move |s: Session| {
        let _ = tx.send(s);
    })));
    Rig {
        host,
        sessions: rx,
        store: Store::new(dir.join("cred-plugins")),
        _dir: dir,
    }
}

fn grant(store: &Store, plugin: &str, mode: &str) -> Grant {
    Grant {
        credential: "cache".into(),
        sandbox: "dine-test-sandbox".into(),
        placeholder: "dine-plugin-0123".into(),
        plugin: store.get(plugin),
        fields: BTreeMap::from([("mode".to_string(), mode.to_string())]),
        secrets: BTreeMap::from([("password".to_string(), SECRET.to_string())]),
    }
}

/// One sandbox connection to the plug-in on `port`: the test's end.
fn connect(host: &std::sync::Arc<Host>, port: u16) -> tokio::io::DuplexStream {
    let (mine, theirs) = tokio::io::duplex(64 * 1024);
    let host = host.clone();
    tokio::spawn(async move { host.serve(port, theirs).await });
    mine
}

async fn read_all(io: &mut tokio::io::DuplexStream) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(10), io.read_to_end(&mut out)).await;
    out
}

async fn next_session(r: &mut Rig) -> Session {
    tokio::time::timeout(Duration::from_secs(10), r.sessions.recv())
        .await
        .expect("a session record")
        .unwrap()
}

fn alive(pid: u32) -> bool {
    // A zombie is gone for this purpose: its state is Z.
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit(')')
            .next()
            .is_some_and(|r| !r.trim_start().starts_with('Z'))
    })
}

async fn wait_dead(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive(pid) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!alive(pid), "plug-in process {pid} still runs");
}

/// `wait_dead` without yielding: no other task of the test's runtime
/// (dined's own, here) runs meanwhile.
fn wait_dead_now(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(pid), "plug-in process {pid} still runs");
}

async fn pid_of(host: &Host, credential: &str) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(p) = host.pid(credential) {
            return p;
        }
        assert!(Instant::now() < deadline, "the plug-in did not start");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[test]
fn installing_copies_the_folder_and_pins_what_it_holds() {
    let r = rig();
    let src = plugin_src("fake", 7600, &["127.0.0.1:1".into()]);
    let i = r.store.install(&src, &Install::default()).unwrap();
    assert_eq!(i.manifest.name, "fake");
    assert!(i.dir.starts_with(r.store.dir()), "{}", i.dir.display());
    assert!(i.dir.join("fake.py").exists());
    assert_eq!(r.store.list().len(), 1);
    // Changing the source later changes nothing installed.
    std::fs::write(src.join("fake.py"), "#!/bin/sh\necho changed\n").unwrap();
    r.store.get("fake").unwrap();
    // Changing the installed copy is found before it runs.
    std::fs::write(i.dir.join("fake.py"), "#!/bin/sh\necho changed\n").unwrap();
    let e = r.store.get("fake").unwrap_err();
    assert!(e.contains("changed since it was installed"), "{e}");
    // Installing again replaces it; removing it leaves nothing.
    std::fs::write(src.join("fake.py"), FAKE).unwrap();
    r.store.install(&src, &Install::default()).unwrap();
    r.store.get("fake").unwrap();
    r.store.remove("fake").unwrap();
    assert!(r.store.get("fake").is_err());
    assert!(r.store.list().is_empty());
    assert!(r.store.remove("fake").is_err());
}

/// A process started while a plug-in is installed (dined starts processes
/// all the time) holds a copy of every file dined has open at that moment
/// until it runs its own program; one holding the plug-in's program open
/// for writing keeps it from running ("Text file busy"), and the plug-in
/// does not start. So the install holds no file open for writing where a
/// process started meanwhile would get it.
#[test]
fn a_process_started_during_an_install_gets_none_of_its_files() {
    let r = rig();
    let src = plugin_src("fake", 7600, &["127.0.0.1:1".into()]);
    // Big enough that each copy takes a while.
    std::fs::write(src.join("data"), vec![7u8; 16 << 20]).unwrap();
    let store = r.store.dir().to_owned();
    let done = std::sync::atomic::AtomicBool::new(false);
    let seen = std::thread::scope(|s| {
        let watch = s.spawn(|| {
            let mut seen = Vec::new();
            // What a process started now would get: this process's files.
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                for e in std::fs::read_dir("/proc/self/fd")
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let Ok(to) = std::fs::read_link(e.path()) else {
                        continue;
                    };
                    let info = format!("/proc/self/fdinfo/{}", e.file_name().to_string_lossy());
                    let flags = std::fs::read_to_string(info)
                        .ok()
                        .and_then(|i| {
                            let f = i.lines().find_map(|l| l.strip_prefix("flags:"))?;
                            u32::from_str_radix(f.trim(), 8).ok()
                        })
                        .unwrap_or(0);
                    if to.starts_with(&store) && flags & 3 != 0 {
                        seen.push(to);
                    }
                }
            }
            seen
        });
        for _ in 0..5 {
            r.store.install(&src, &Install::default()).unwrap();
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        watch.join().unwrap()
    });
    assert!(
        seen.is_empty(),
        "open for writing where a new process gets it: {seen:?}"
    );
}

#[test]
fn installing_takes_overrides_and_refuses_what_it_cannot_pin() {
    let r = rig();
    let src = plugin_src("fake", 7600, &["127.0.0.1:1".into()]);
    let i = r
        .store
        .install(
            &src,
            &Install {
                name: Some("fake-two".into()),
                port: Some(7601),
                upstreams: Some(vec!["cache.example.com:6379".into()]),
                exec: None,
            },
        )
        .unwrap();
    assert_eq!(i.manifest.name, "fake-two");
    assert_eq!(i.manifest.port, 7601);
    assert_eq!(i.manifest.upstreams, vec!["cache.example.com:6379"]);
    // The installed manifest says so too.
    let m = dine_proto::cred_plugin::Manifest::parse(
        &std::fs::read(i.dir.join("dine-plugin.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(m.name, "fake-two");
    // A port another plug-in serves on.
    let e = r
        .store
        .install(
            &src,
            &Install {
                port: Some(7601),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(e.contains("7601") && e.contains("fake-two"), "{e}");
    // Bad overrides are checked like the manifest.
    assert!(
        r.store
            .install(
                &src,
                &Install {
                    upstreams: Some(vec!["*".into()]),
                    ..Default::default()
                }
            )
            .is_err()
    );
    // A link could point anywhere: refused.
    std::os::unix::fs::symlink("/etc/passwd", src.join("link")).unwrap();
    let e = r.store.install(&src, &Install::default()).unwrap_err();
    assert!(e.contains("link"), "{e}");
    std::fs::remove_file(src.join("link")).unwrap();
    // The program must be there and runnable.
    std::fs::remove_file(src.join("fake.py")).unwrap();
    assert!(r.store.install(&src, &Install::default()).is_err());
}

#[test]
fn placeholders_differ_per_sandbox_and_credential() {
    let k = [7u8; 32];
    let a = dine::cred_plugin::placeholder(&k, "sb-a", "cache");
    assert!(
        a.starts_with("dine-plugin-") && a.len() == "dine-plugin-".len() + 40,
        "{a}"
    );
    assert_eq!(a, dine::cred_plugin::placeholder(&k, "sb-a", "cache"));
    assert_ne!(a, dine::cred_plugin::placeholder(&k, "sb-b", "cache"));
    assert_ne!(a, dine::cred_plugin::placeholder(&k, "sb-a", "queue"));
    assert_ne!(
        a,
        dine::cred_plugin::placeholder(&[8u8; 32], "sb-a", "cache")
    );
}

#[tokio::test]
async fn a_connection_reaches_the_plugin_and_lands_in_the_audit_log() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    let mut c = connect(&r.host, 7600);
    c.write_all(b"ping").await.unwrap();
    let mut buf = [0u8; 9];
    tokio::time::timeout(Duration::from_secs(10), c.read_exact(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf, b"echo:ping");
    drop(c);
    let s = next_session(&mut r).await;
    assert_eq!(s.credential, "cache");
    assert_eq!(s.plugin, "fake");
    assert_eq!(s.protocol, "fake");
    assert_eq!(s.bytes_from_client, 4);
    assert_eq!(s.bytes_to_client, 9);
    assert!(s.ended_ms >= s.started_ms);
    assert!(s.end.contains("done echo"), "{}", s.end);
    // A port no plug-in serves: nothing there.
    let mut c = connect(&r.host, 7602);
    assert!(read_all(&mut c).await.is_empty());
}

#[tokio::test]
async fn the_secret_reaches_the_plugin_on_its_socket_only() {
    let r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "self")]);
    let pid = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    let got = String::from_utf8(read_all(&mut c).await).unwrap();
    let v: serde_json::Value = serde_json::from_str(&got).unwrap();
    assert!(!got.contains(SECRET), "{got}");
    // Not in its arguments or environment, which other processes can read.
    for f in ["cmdline", "environ"] {
        let b = std::fs::read(format!("/proc/{pid}/{f}")).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&b).contains(SECRET), "{f}");
    }
    // Its environment is dine's minimal one, not dined's.
    let env = v["env"].as_object().unwrap();
    assert!(
        env.keys()
            .all(|k| ["PATH", "LANG", "LC_CTYPE"].contains(&k.as_str())),
        "{env:?}"
    );
}

#[tokio::test]
async fn it_reaches_only_its_upstreams_and_only_through_dined() {
    let mut r = rig();
    let up = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_port = up.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = up.accept().await {
            let mut b = [0u8; 2];
            if s.read_exact(&mut b).await.is_ok() {
                let _ = s.write_all(b"hello from upstream").await;
            }
        }
    });
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let other_port = other.local_addr().unwrap().port();
    r.store
        .install(
            &plugin_src("fake", 7600, &[format!("127.0.0.1:{up_port}")]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "dial")]);
    let ask = |line: String| {
        let host = r.host.clone();
        async move {
            let mut c = connect(&host, 7600);
            c.write_all(line.as_bytes()).await.unwrap();
            String::from_utf8(read_all(&mut c).await).unwrap()
        }
    };
    assert_eq!(
        ask(format!("127.0.0.1 {up_port}\n")).await,
        "up:hello from upstream"
    );
    for (line, why) in [
        (format!("127.0.0.1 {other_port}\n"), "not one of"),
        (format!("localhost {up_port}\n"), "not one of"),
        ("169.254.169.254 80\n".to_string(), "not one of"),
    ] {
        let got = ask(line.clone()).await;
        assert!(
            got.starts_with("refused: ") && got.contains(why),
            "{line}: {got}"
        );
    }
    // Each refusal is in the session's audit record.
    let mut sessions = Vec::new();
    for _ in 0..4 {
        sessions.push(next_session(&mut r).await);
    }
    assert!(
        sessions.iter().all(|s| s.end.contains("done dial")),
        "{sessions:?}"
    );
    // Where each session connected, or was refused, is in its record.
    let ok = format!("127.0.0.1:{up_port}");
    assert!(
        sessions.iter().any(|s| s.upstreams == vec![ok.clone()]),
        "{sessions:?}"
    );
    let refused: Vec<&String> = sessions
        .iter()
        .flat_map(|s| &s.upstreams)
        .filter(|u| u.starts_with("refused "))
        .collect();
    assert_eq!(refused.len(), 3, "{sessions:?}");
    assert!(
        refused.iter().any(|u| u.contains("169.254.169.254:80")),
        "{refused:?}"
    );
}

#[test]
fn a_name_reaches_no_loopback_link_local_or_unspecified_address() {
    use dine::cred_plugin::address_allowed;
    let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
    for a in ["10.0.0.5", "192.168.1.2", "8.8.8.8", "fd00::1"] {
        assert!(address_allowed(ip(a), false), "{a}");
    }
    for a in [
        "127.0.0.1",
        "::1",
        "169.254.169.254",
        "fe80::1",
        "0.0.0.0",
        "::",
        "224.0.0.1",
        "255.255.255.255",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "fd00:ec2::254",
        "100.100.100.200",
        "64:ff9b::a9fe:a9fe",
        "64:ff9b::7f00:1",
    ] {
        assert!(!address_allowed(ip(a), false), "{a}");
    }
    // An upstream naming the machine itself may reach its loopback.
    assert!(address_allowed(ip("127.0.0.1"), true));
    assert!(!address_allowed(ip("169.254.169.254"), true));
}

#[tokio::test]
async fn a_plugin_writing_its_secret_toward_the_sandbox_is_cut_off() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "leak")]);
    let pid = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    let got = read_all(&mut c).await;
    let text = String::from_utf8_lossy(&got);
    assert!(!text.contains(SECRET), "{text}");
    // Not even its first part.
    assert!(!text.contains(&SECRET[..10]), "{text}");
    let s = next_session(&mut r).await;
    assert!(s.end.contains("secret"), "{}", s.end);
    wait_dead(pid).await;
}

#[test]
fn the_plugins_own_log_lines_never_hold_its_secret() {
    let line = format!("started with {SECRET} and {SECRET}");
    let out = dine::cred_plugin::scrub(&line, &[SECRET.as_bytes().to_vec()]);
    assert!(!out.contains(SECRET), "{out}");
    assert!(out.contains("started with"), "{out}");
}

#[tokio::test]
async fn revoking_the_grant_kills_the_plugin_and_its_sessions_at_once() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    let pid = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    c.write_all(b"a").await.unwrap();
    let mut b = [0u8; 6];
    c.read_exact(&mut b).await.unwrap();
    let t = Instant::now();
    r.host.set(Vec::new());
    assert!(read_all(&mut c).await.is_empty());
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    wait_dead(pid).await;
    let s = next_session(&mut r).await;
    assert!(s.end.contains("revoked"), "{}", s.end);
    // Nothing serves its port any more.
    let mut c = connect(&r.host, 7600);
    assert!(read_all(&mut c).await.is_empty());
}

#[tokio::test]
async fn removing_the_plugin_kills_it_and_a_changed_credential_restarts_it() {
    let r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    let first = pid_of(&r.host, "cache").await;
    // The same grant again: the same process.
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    assert_eq!(pid_of(&r.host, "cache").await, first);
    // A new value: a new process, the old one gone.
    let mut g = grant(&r.store, "fake", "echo");
    g.secrets
        .insert("password".into(), "another-real-secret-91".into());
    r.host.set(vec![g]);
    wait_dead(first).await;
    let second = pid_of(&r.host, "cache").await;
    assert_ne!(first, second);
    r.store.remove("fake").unwrap();
    r.host.stop_plugin("fake");
    wait_dead(second).await;
    assert_eq!(r.host.pid("cache"), None);
}

#[tokio::test]
async fn a_plugin_that_will_not_speak_the_protocol_serves_nothing() {
    let mut r = rig();
    let src = plugin_src("fake", 7600, &["127.0.0.1:1".into()]);
    std::fs::write(src.join("wrong-version"), "").unwrap();
    r.store.install(&src, &Install::default()).unwrap();
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    let mut c = connect(&r.host, 7600);
    c.write_all(b"ping").await.unwrap();
    assert!(read_all(&mut c).await.is_empty());
    let s = next_session(&mut r).await;
    assert!(s.end.contains("version 2"), "{}", s.end);
    // A grant whose plug-in is not installed here says so.
    let mut g = grant(&r.store, "nope", "echo");
    g.credential = "other".into();
    assert!(g.plugin.is_err());
}

#[tokio::test]
async fn a_plugin_that_exits_is_started_again_for_the_next_connection_but_not_in_a_loop() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "stay")]);
    let first = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    let got = String::from_utf8(read_all(&mut c).await).unwrap();
    assert_eq!(got, format!("pid:{first}"));
    next_session(&mut r).await;
    // It dies, and the next connection comes before dined has seen that
    // (none of dined's tasks runs in between), as on a busy machine.
    let pid = rustix::process::Pid::from_raw(first as i32).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
    wait_dead_now(first);
    // Right after it exited: refused, not started again at once.
    let mut c = connect(&r.host, 7600);
    assert!(read_all(&mut c).await.is_empty());
    let s = next_session(&mut r).await;
    assert!(
        s.end.contains("exited") || s.end.contains("closed its socket"),
        "{}",
        s.end
    );
    // A moment later the next connection starts it again.
    tokio::time::sleep(dine::cred_plugin::RESTART_AFTER).await;
    let mut c = connect(&r.host, 7600);
    let got = String::from_utf8(read_all(&mut c).await).unwrap();
    let second: u32 = got.strip_prefix("pid:").unwrap().parse().unwrap();
    assert_ne!(first, second);
}

#[tokio::test]
async fn a_secret_split_by_a_pause_is_still_cut_off() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "slowleak")]);
    let pid = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    let got = read_all(&mut c).await;
    let text = String::from_utf8_lossy(&got);
    assert!(!text.contains(SECRET), "{text}");
    let s = next_session(&mut r).await;
    assert!(s.end.contains("secret"), "{}", s.end);
    wait_dead(pid).await;
}

#[tokio::test]
async fn a_plugin_dialing_for_no_session_or_saying_nonsense_is_stopped_without_its_secret_in_the_log()
 {
    for mode in ["baddial", "badmsg"] {
        let mut r = rig();
        r.store
            .install(
                &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
                &Install::default(),
            )
            .unwrap();
        r.host.set(vec![grant(&r.store, "fake", mode)]);
        let pid = pid_of(&r.host, "cache").await;
        let mut c = connect(&r.host, 7600);
        read_all(&mut c).await;
        let s = next_session(&mut r).await;
        assert!(s.end.contains("protocol"), "{mode}: {}", s.end);
        assert!(!s.end.contains(SECRET), "{mode}: {}", s.end);
        wait_dead(pid).await;
        // And the next connection's refusal says why, without it too.
        let mut c = connect(&r.host, 7600);
        read_all(&mut c).await;
        let s = next_session(&mut r).await;
        assert!(!s.end.contains(SECRET), "{mode}: {}", s.end);
    }
}

#[tokio::test]
async fn a_plugin_changed_after_install_is_not_started_again() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "crash")]);
    let first = pid_of(&r.host, "cache").await;
    let mut c = connect(&r.host, 7600);
    read_all(&mut c).await;
    next_session(&mut r).await;
    wait_dead(first).await;
    let dir = r.store.get("fake").unwrap().dir;
    std::fs::write(dir.join("fake.py"), "#!/bin/sh\nexit 0\n").unwrap();
    tokio::time::sleep(dine::cred_plugin::RESTART_AFTER).await;
    let mut c = connect(&r.host, 7600);
    assert!(read_all(&mut c).await.is_empty());
    let s = next_session(&mut r).await;
    assert!(
        s.end.contains("changed since it was installed"),
        "{}",
        s.end
    );
}

#[test]
fn installing_never_follows_a_link_to_the_program() {
    let r = rig();
    let src = plugin_src("fake", 7600, &["127.0.0.1:1".into()]);
    let link = temp("link").join("prog");
    std::os::unix::fs::symlink("/etc/passwd", &link).unwrap();
    let e = r
        .store
        .install(
            &src,
            &Install {
                exec: Some(link),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(e.contains("plain file"), "{e}");
}

#[tokio::test]
async fn a_plugin_serves_at_most_its_share_of_sessions_at_once() {
    let mut r = rig();
    r.store
        .install(
            &plugin_src("fake", 7600, &["127.0.0.1:1".into()]),
            &Install::default(),
        )
        .unwrap();
    r.host.set(vec![grant(&r.store, "fake", "echo")]);
    pid_of(&r.host, "cache").await;
    let mut open = Vec::new();
    for _ in 0..dine::cred_plugin::MAX_SESSIONS {
        let mut c = connect(&r.host, 7600);
        c.write_all(b"x").await.unwrap();
        let mut b = [0u8; 6];
        c.read_exact(&mut b).await.unwrap();
        open.push(c);
    }
    let mut extra = connect(&r.host, 7600);
    assert!(read_all(&mut extra).await.is_empty());
    let s = next_session(&mut r).await;
    assert!(s.end.contains("at most"), "{}", s.end);
}
