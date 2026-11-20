//! Stopping one agent, and deleting a whole sandbox, from outside it.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::{AgentId, AgentStatus, SandboxState};
use std::time::{Duration, Instant};

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn kill_stops_one_agent_for_good_and_rm_deletes_the_sandbox() {
    let d = Dine::start();
    let first = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&first).await;
    let ws = first.workspace.to_string();
    let out = d.cli(&["agent", &ws, "--agent", SHELL, "--no-attach"]);
    let second: AgentId = String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    d.wait_started(&second).await;

    // `dine kill` returns once the agent's process is gone.
    d.cli(&["kill", &first.to_string()]);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (w, a) = d.agent(&first).await;
        if matches!(a.status, AgentStatus::Exited { .. }) {
            assert!(a.stopped, "a killed agent is marked stopped: {a:?}");
            assert_eq!(w.state, SandboxState::Running, "the sandbox keeps running");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "never exited: {a:?}\n{}",
            d.log()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mut t = d.attach(&second).await;
    t.until("ready").await;
    assert!(
        t.run("echo still-$((1+1))").await.contains("still-2"),
        "the other agent keeps working"
    );
    drop(t);

    // A restart brings back the agents that were running, not the stopped one.
    d.cli(&["stop", &ws]);
    d.cli(&["start", &ws]);
    d.wait_started(&second).await;
    let (_, a) = d.agent(&first).await;
    assert!(
        matches!(a.status, AgentStatus::Exited { .. }) && a.stopped,
        "{a:?}"
    );

    d.cli(&["rm", &ws]);
    assert!(d.workspaces().await.is_empty());
    let sandboxes = std::process::Command::new("msb")
        .arg("ls")
        .output()
        .unwrap();
    let listed = String::from_utf8_lossy(&sandboxes.stdout);
    assert!(
        !listed.contains(&first.workspace.sandbox_name()),
        "the VM is gone: {listed}"
    );
}

/// A stopped sandbox boots again on its own disk, in a unit of its own, and
/// its agent comes back with the files it wrote.
#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn a_stopped_sandbox_starts_again_with_its_files_and_its_agent() {
    use dine_proto::{Request, Response};
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    t.run("echo kept > /home/dine/kept-across-stop").await;
    drop(t);

    let ws = agent.workspace.clone();
    let workspace = ws.clone();
    assert_eq!(d.request(Request::Stop { workspace }).await, Response::Ok);
    let workspace = ws.clone();
    assert_eq!(d.request(Request::Start { workspace }).await, Response::Ok);
    d.wait_restarted(&agent).await;
    let (w, _) = d.agent(&agent).await;
    assert_eq!(
        w.state,
        SandboxState::Running,
        "{:?}\n{}",
        w.detail,
        d.log()
    );

    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let out = t.run("cat /home/dine/kept-across-stop").await;
    assert!(out.contains("kept"), "the files survive: {out}");
    let workspace = ws.clone();
    assert_eq!(
        d.request(Request::FailureLog { workspace }).await,
        Response::FailureLog { log: None },
        "nothing failed"
    );
}
