//! `dine-guest health`: what dined's watchdog learns about a sandbox, from
//! real sessions and from kernel log records and /proc trees laid out here.

use dine_guest::health::{oom_kills, session_cpu_ms};
use dine_proto::health::{GuestHealth, OomKill};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_dine-guest");

#[test]
fn oom_kills_are_read_from_kernel_log_records() {
    let log = "\
6,100,58394481,-;virtio_mem virtio1: plugged size: 0x0
3,512,9000000,-;Out of memory: Killed process 4242 (rustc) total-vm:3120000kB, anon-rss:2900000kB, file-rss:0kB
3,600,9100000,-;Memory cgroup out of memory: Killed process 77 (node) total-vm:1kB
4,601,9100001,-;oom_reaper: reaped process 77 (node), now anon-rss:0kB
3,700,9200000,c;Out of memory: Killed process 9 (cargo build) total-vm:1kB
";
    assert_eq!(
        oom_kills(log),
        vec![
            OomKill {
                seq: 512,
                pid: 4242,
                name: "rustc".into()
            },
            OomKill {
                seq: 600,
                pid: 77,
                name: "node".into()
            },
            OomKill {
                seq: 700,
                pid: 9,
                name: "cargo build".into()
            },
        ]
    );
    assert!(oom_kills("garbage\n;;;\n3,x,1,-;Out of memory: Killed process y (z)").is_empty());
}

/// A /proc with the given processes: (pid, session, utime, stime, cutime, cstime).
fn fake_proc(procs: &[(i32, i32, u64, u64, u64, u64)]) -> PathBuf {
    let root = tempdir();
    for (pid, sid, u, s, cu, cs) in procs {
        let dir = root.join(pid.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        // pid (comm) state ppid pgrp session tty tpgid flags minflt cminflt
        // majflt cmajflt utime stime cutime cstime ...
        let stat = format!(
            "{pid} (a (weird) name) S 1 {pid} {sid} 0 -1 0 0 0 0 0 {u} {s} {cu} {cs} 20 0 1 0"
        );
        std::fs::write(dir.join("stat"), stat).unwrap();
    }
    std::fs::create_dir_all(root.join("self")).unwrap();
    root
}

#[test]
fn a_sessions_cpu_time_counts_every_process_in_it_and_no_other() {
    let proc = fake_proc(&[
        (10, 10, 100, 50, 7, 3),
        (11, 10, 200, 0, 0, 0),
        (12, 99, 5000, 5000, 0, 0),
    ]);
    // 360 ticks at 100 a second.
    assert_eq!(session_cpu_ms(&proc, 10, 100), 3600);
    assert_eq!(session_cpu_ms(&proc, 404, 100), 0);
}

#[test]
fn health_tells_a_live_session_from_one_whose_server_is_gone() {
    let dir = tempdir();
    let mut live = start(&dir, "h1", &["sh", "-c", "echo hi; sleep 30"]);
    let mut dead = start(&dir, "h2", &["sleep", "30"]);
    // Its server killed outright: the socket file stays, nobody answers.
    dead.kill().unwrap();
    dead.wait().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let h = health(&dir, &["h1", "h2", "h3"]);
    let one = &h.sessions["h1"];
    assert!(
        one.server && one.pid.is_some() && one.exit.is_none(),
        "{h:?}"
    );
    assert!(one.quiet_ms.is_some() && one.cpu_ms.is_some(), "{h:?}");
    for gone in ["h2", "h3"] {
        assert!(!h.sessions[gone].server, "{gone}: {h:?}");
    }
    live.kill().unwrap();
    live.wait().unwrap();
}

#[test]
fn quiet_time_grows_while_the_program_prints_nothing_and_a_hook_resets_it() {
    let dir = tempdir();
    let script = format!("echo start; sleep 1.2; {BIN} hook working; sleep 30");
    let mut s = start(&dir, "h4", &["sh", "-c", &script]);
    std::thread::sleep(Duration::from_millis(900));
    let before = health(&dir, &["h4"]).sessions["h4"].quiet_ms.unwrap();
    assert!(before >= 500, "quiet for {before} ms");
    // The hook runs at 1.2 s: from then the quiet time starts again. Read
    // until it drops, not at a fixed time, so a busy machine cannot fail it.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut last = before;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let now = health(&dir, &["h4"]).sessions["h4"].quiet_ms.unwrap();
        if now < last {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the hook was never progress: quiet {before} ms, then {now} ms"
        );
        last = now;
    }
    s.kill().unwrap();
    s.wait().unwrap();
}

#[test]
fn an_exited_program_reports_its_code() {
    let dir = tempdir();
    let mut s = start(&dir, "h5", &["sh", "-c", "exit 137"]);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let h = health(&dir, &["h5"]);
        if h.sessions["h5"].exit == Some(137) {
            assert!(h.sessions["h5"].server && h.sessions["h5"].pid.is_none());
            break;
        }
        assert!(Instant::now() < deadline, "{h:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
    s.kill().unwrap();
    s.wait().unwrap();
}

#[test]
fn reap_ends_what_a_dead_server_left_running_and_frees_the_id() {
    let dir = tempdir();
    // A program that outlives its terminal, as a harness ignoring SIGHUP may.
    let mut s = start(&dir, "h6", &["sh", "-c", "trap '' HUP; sleep 300 & wait"]);
    std::thread::sleep(Duration::from_millis(300));
    // Every process that carries the session's mark: the shell and its sleep.
    let left = |id: &str| {
        let mark = format!("DINE_SESSION={id}");
        std::fs::read_dir("/proc")
            .unwrap()
            .flatten()
            .filter(|e| {
                std::fs::read(e.path().join("environ"))
                    .is_ok_and(|env| env.split(|b| *b == 0).any(|kv| kv == mark.as_bytes()))
            })
            .count()
    };
    assert!(left("h6") >= 1);
    let reap = || {
        Command::new(BIN)
            .env("DINE_RUN", &dir)
            .args(["session", "reap", "h6"])
            .output()
            .unwrap()
    };
    assert!(!reap().status.success(), "refused while the server answers");
    s.kill().unwrap();
    s.wait().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(left("h6") >= 1, "still running without its server");
    let out = reap();
    assert!(out.status.success(), "{out:?}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while left("h6") > 0 {
        assert!(Instant::now() < deadline, "the leftover still runs");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!dir.join("h6.sock").exists());
}

fn health(run_dir: &Path, ids: &[&str]) -> GuestHealth {
    let out = Command::new(BIN)
        .env("DINE_RUN", run_dir)
        .arg("health")
        .args(ids)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A session server a test started, ended when the test is done, failed
/// or not: one left behind keeps running for good and holds the test
/// run's output open, so `cargo test | tail` never ends.
struct Server(Child);

impl std::ops::Deref for Server {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl std::ops::DerefMut for Server {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(run_dir: &Path, id: &str, argv: &[&str]) -> Server {
    let child = Command::new(BIN)
        .env("DINE_RUN", run_dir)
        .args(["session", "run", id, "--"])
        .args(argv)
        .spawn()
        .unwrap();
    let sock = run_dir.join(format!("{id}.sock"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !sock.exists() {
        assert!(Instant::now() < deadline, "session socket never appeared");
        std::thread::sleep(Duration::from_millis(20));
    }
    Server(child)
}

fn tempdir() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let d = std::env::temp_dir().join(format!(
        "dine-guest-health-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A session server from an older dine-guest closes a connection that
/// sends a frame it does not know, the probe included: it still runs.
#[test]
fn a_server_that_does_not_answer_the_probe_is_still_there() {
    let dir = tempdir();
    let listener = std::os::unix::net::UnixListener::bind(dir.join("h6.sock")).unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            drop(conn);
        }
    });
    let h = health(&dir, &["h6"]).sessions["h6"].clone();
    assert!(h.server, "{h:?}");
    assert_eq!(h.exit, None);
}

/// Which build of dine-guest is installed (the health command is it) and
/// which build each session's server runs, as the SHA-256 of the binary:
/// what dined compares with the build it ships, to move sessions onto a
/// new one after an upgrade.
#[test]
fn health_says_which_build_is_installed_and_which_each_session_runs() {
    use sha2::Digest;
    let want: String = sha2::Sha256::digest(std::fs::read(BIN).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let dir = tempdir();
    let mut s = start(&dir, "b1", &["sleep", "30"]);
    let h = health(&dir, &["b1"]);
    assert_eq!(h.guest.as_deref(), Some(want.as_str()));
    assert_eq!(h.sessions["b1"].guest.as_deref(), Some(want.as_str()));
    s.kill().unwrap();
    s.wait().unwrap();
}

fn health_home(run_dir: &Path, home: &Path, ids: &[&str]) -> GuestHealth {
    let out = Command::new(BIN)
        .env("DINE_RUN", run_dir)
        .env("HOME", home)
        .arg("health")
        .args(ids)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// An agent whose turn ended may still have work running in its sandbox:
/// a build, a test run, a watcher it started in the background, even one
/// that left its process group. Every process its session started that is
/// not its program or one of its MCP servers is listed as busy work, so
/// dine never ends the session while it runs.
#[test]
fn a_session_with_background_work_is_busy_and_one_with_only_its_mcp_servers_is_not() {
    let dir = tempdir();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    // Claude Code's config names one MCP server: `sleep 301`.
    std::fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"pw":{"command":"sleep","args":["301"]}}}"#,
    )
    .unwrap();
    // A program with its MCP server only.
    let mut quiet = start(&dir, "q1", &["sh", "-c", "sleep 301 & wait"]);
    // A program that left a build running in the background, in a
    // session of its own (as nohup setsid does).
    let mut busy = start(
        &dir,
        "q2",
        &[
            "sh",
            "-c",
            "setsid sleep 302 & sleep 301 & sh -c 'sleep 301; sleep 303' & wait",
        ],
    );
    std::thread::sleep(Duration::from_millis(300));
    let h = health_home(&dir, &home, &["q1", "q2"]);
    assert_eq!(h.sessions["q1"].busy.as_deref(), Some(&[][..]), "{h:?}");
    // The build, and a shell the harness ran (even one running something
    // named like its MCP server), with what runs in it.
    let work = h.sessions["q2"].busy.clone().unwrap();
    assert_eq!(work.len(), 3, "{work:?}");
    assert!(work.iter().any(|w| w.contains("sleep 302")), "{work:?}");
    assert!(
        work.iter()
            .any(|w| w.contains("sh -c sleep 301; sleep 303")),
        "{work:?}"
    );
    for s in [&mut quiet, &mut busy] {
        s.kill().unwrap();
        s.wait().unwrap();
    }
    let _ = Command::new("pkill").args(["-f", "sleep 30[123]"]).status();
}

/// Google Antigravity (agy) starts the MCP servers of its own config,
/// `~/.gemini/config/mcp_config.json`, as soon as it starts. Those are its
/// MCP servers, not work: an idle agy session is not busy, so a restart
/// for new rules or a new dine-guest does not wait on it for ever.
#[test]
fn an_agy_session_with_only_its_mcp_servers_is_not_busy() {
    let dir = tempdir();
    let home = dir.join("home");
    std::fs::create_dir_all(home.join(".gemini/config")).unwrap();
    std::fs::write(
        home.join(".gemini/config/mcp_config.json"),
        r#"{"mcpServers":{"playwright":{"command":"sleep","args":["304"]}}}"#,
    )
    .unwrap();
    let mut agy = start(&dir, "g1", &["sh", "-c", "sleep 304 & wait"]);
    std::thread::sleep(Duration::from_millis(300));
    let h = health_home(&dir, &home, &["g1"]);
    assert_eq!(h.sessions["g1"].busy.as_deref(), Some(&[][..]), "{h:?}");
    agy.kill().unwrap();
    agy.wait().unwrap();
    let _ = Command::new("pkill").args(["-f", "sleep 304"]).status();
}

/// What dine counts as a running tool getting somewhere: the CPU its
/// processes use and what they write. A hung command uses and writes none.
#[test]
fn a_sessions_tool_reports_the_cpu_it_uses_and_what_it_writes() {
    let dir = tempdir();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut hung = start(&dir, "t1", &["sh", "-c", "sleep 305 & wait"]);
    let mut spin = start(
        &dir,
        "t2",
        &["sh", "-c", "sh -c 'while :; do :; done' tool-spin & wait"],
    );
    let mut writer = start(
        &dir,
        "t3",
        &[
            "sh",
            "-c",
            "sh -c 'while :; do echo x; sleep 0.01; done >/dev/null' tool-write & wait",
        ],
    );
    // Each server answers once it runs its program and the tool started.
    let ids = ["t1", "t2", "t3"];
    let ready = |h: &GuestHealth| {
        ids.iter()
            .all(|i| h.sessions[*i].busy.as_ref().is_some_and(|b| !b.is_empty()))
    };
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let a = loop {
        let h = health_home(&dir, &home, &ids);
        if ready(&h) {
            break h;
        }
        assert!(std::time::Instant::now() < deadline, "{h:?}");
        std::thread::sleep(Duration::from_millis(50));
    };
    std::thread::sleep(Duration::from_millis(700));
    let b = health_home(&dir, &home, &["t1", "t2", "t3"]);
    let used = |id: &str| {
        let s = (&a.sessions[id], &b.sessions[id]);
        (
            s.1.busy_cpu_ms.unwrap() - s.0.busy_cpu_ms.unwrap(),
            s.1.busy_io.unwrap() - s.0.busy_io.unwrap(),
        )
    };
    assert_eq!(used("t1"), (0, 0), "{a:?}\n{b:?}");
    assert!(used("t2").0 >= 300, "{:?}", used("t2"));
    assert!(used("t3").1 > 0, "{:?}", used("t3"));
    for s in [&mut hung, &mut spin, &mut writer] {
        s.kill().unwrap();
        s.wait().unwrap();
    }
    let _ = Command::new("pkill")
        .args(["-f", "sleep 305|tool-spin|tool-write"])
        .status();
}
