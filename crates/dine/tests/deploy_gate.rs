//! The deploy gate (`dine deploy-check`, docs/deploy.md#the-deploy-gate):
//! a snapshot of every sandbox and agent saved before dined restarts, and
//! compared with what the new dined reports. Against the stand-in `msb` of
//! `common::fake`.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};
use dine_proto::AgentId;
use std::path::PathBuf;
use std::process::Output;

async fn up() -> (World, AgentId) {
    let w = World::start_with(vec![("DINE_WATCHDOG_MS".into(), "150".into())]);
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    std::fs::write(session(&w, &id, ".out"), "the agent's screen\r\n").unwrap();
    (w, id)
}

fn session(w: &World, id: &AgentId, ext: &str) -> PathBuf {
    w.guest(id).join(format!("run/sessions/{id}{ext}"))
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

/// The agent's terminal as it really runs: a dine-guest session server in
/// the sandbox, which dined attaches to through the real dine-guest.
async fn up_real() -> (World, AgentId, std::process::Child) {
    let guest = common::guest_bin();
    let w = World::start_with(vec![
        ("DINE_WATCHDOG_MS".into(), "150".into()),
        ("DINE_TEST_GUEST".into(), guest.display().to_string()),
    ]);
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    let run = w.guest(&id).join("run/dine");
    std::fs::create_dir_all(&run).unwrap();
    let server = std::process::Command::new(&guest)
        .env("DINE_RUN", &run)
        .args(["session", "run", &id.to_string(), "--", "sh", "-c"])
        .arg("echo the agents screen; sleep 600")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let sock = run.join(format!("{id}.sock"));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !sock.exists() {
        assert!(std::time::Instant::now() < deadline, "no session socket");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    (w, id, server)
}

/// A restart that kept every program running, and every terminal drawing,
/// passes the gate.
#[tokio::test]
async fn a_restart_that_kept_the_agents_running_passes() {
    let (mut w, id, mut server) = up_real().await;
    let file = w.msb.join("before.json");
    let file = file.to_str().unwrap();
    w.d.cli(&["deploy-check", "save", file]);
    let saved = std::fs::read_to_string(file).unwrap();
    assert!(saved.contains(&id.to_string()), "{saved}");
    // The agent's program and terminal were seen, so both are compared.
    assert!(saved.contains("\"pid\": 1"), "{saved}");
    assert!(saved.contains("\"attaches\": true"), "{saved}");
    w.d.restart();
    let out = w.d.run(&["deploy-check", "compare", file], "");
    let _ = server.kill();
    assert!(out.status.success(), "{}\n{}", text(&out), w.d.log());
}

/// A restart after which an agent's terminal no longer draws fails the
/// gate, though its program runs on and its status still shows: here its
/// session server can open no more connections, as one that had run out
/// of file descriptors could not.
#[tokio::test]
async fn a_restart_after_which_a_terminal_no_longer_draws_fails() {
    use rustix::process::{Pid, Resource, Rlimit, getrlimit, prlimit};
    let (mut w, id, mut server) = up_real().await;
    let file = w.msb.join("before.json");
    let file = file.to_str().unwrap();
    w.d.cli(&["deploy-check", "save", file]);
    let saved = std::fs::read_to_string(file).unwrap();
    assert!(saved.contains("\"attaches\": true"), "{saved}");
    w.d.restart();
    let open = std::fs::read_dir(format!("/proc/{}/fd", server.id()))
        .unwrap()
        .count() as u64;
    let none = Rlimit {
        current: Some(open),
        maximum: getrlimit(Resource::Nofile).maximum,
    };
    prlimit(Pid::from_raw(server.id() as i32), Resource::Nofile, none).unwrap();
    let out = w.d.run(&["deploy-check", "compare", file], "");
    let _ = server.kill();
    assert!(!out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains(&format!("agent {id}'s terminal no longer attaches")),
        "{}",
        text(&out)
    );
}

/// A restart under which an agent's program ended fails the gate, naming
/// the agent.
#[tokio::test]
async fn a_restart_that_ended_an_agents_program_fails() {
    let (mut w, id) = up().await;
    let file = w.msb.join("before.json");
    let file = file.to_str().unwrap();
    w.d.cli(&["deploy-check", "save", file]);
    std::fs::write(session(&w, &id, ".exit"), "137").unwrap();
    w.d.restart();
    let out = w.d.run(&["deploy-check", "compare", file], "");
    assert!(!out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains(&format!("agent {id}")),
        "{}",
        text(&out)
    );
}

/// The app's own path: browsers that had the app open before the restart
/// reconnect through the sign-in proxy by themselves; the new dined must
/// take them back, or the update is put back.
mod the_app_comes_back {
    use dine::update::gate::{AppCheck, app_check};
    use dine_proto::update::LanStats;

    fn stats(open: u64, accepted: u64, refused: u64) -> Option<LanStats> {
        Some(LanStats {
            open,
            accepted,
            refused,
        })
    }

    #[test]
    fn no_app_open_before_is_not_checked() {
        assert_eq!(
            app_check(stats(0, 9, 0), stats(0, 0, 0), false),
            AppCheck::Skip
        );
        assert_eq!(app_check(None, stats(0, 0, 0), false), AppCheck::Skip);
    }

    #[test]
    fn an_app_open_before_must_be_taken_back() {
        assert_eq!(
            app_check(stats(2, 5, 0), stats(1, 1, 0), false),
            AppCheck::Pass
        );
        assert_eq!(
            app_check(stats(2, 5, 0), stats(0, 0, 0), false),
            AppCheck::Wait
        );
        assert!(matches!(
            app_check(stats(2, 5, 0), stats(0, 0, 0), true),
            AppCheck::Fail(_)
        ));
    }

    #[test]
    fn refusing_the_app_fails_at_once() {
        let AppCheck::Fail(why) = app_check(stats(1, 3, 0), stats(0, 0, 4), false) else {
            panic!()
        };
        assert!(why.contains("refused"), "{why}");
    }

    #[test]
    fn a_dined_that_reports_nothing_after_fails_once_the_wait_is_over() {
        assert_eq!(app_check(stats(1, 1, 0), None, false), AppCheck::Wait);
        assert!(matches!(
            app_check(stats(1, 1, 0), None, true),
            AppCheck::Fail(_)
        ));
    }
}
