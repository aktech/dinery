//! After a dined restart, an agent whose program kept running reports that
//! same program (its pid) at once: dined attaches to its existing session
//! when it takes the running sandbox back, instead of waiting for a
//! watchdog pass, which skips a sandbox for as long as anything else holds
//! it (a pause attempt, a failed health check). Before, an idle agent
//! could show no program after a restart, and the deploy gate reported it
//! disturbed ("no longer reports its program") although it ran on.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};
use dine_proto::{AgentId, AgentStatus, SandboxState};
use std::time::{Duration, Instant};

async fn pid_of(w: &World, id: &AgentId) -> Option<u32> {
    let (ws, a) = w.d.agent(id).await;
    (ws.state == SandboxState::Running)
        .then_some(a.pid)
        .flatten()
}

#[tokio::test]
async fn an_idle_agent_reports_its_running_program_right_after_a_dined_restart() {
    // A watchdog pass every 10 minutes: only taking the sandbox back can
    // learn the pid within the test.
    let mut w = World::start_with(vec![("DINE_WATCHDOG_MS".into(), "600000".into())]);
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    let session = w.guest(&id).join(format!("run/sessions/{id}.pid"));
    std::fs::write(&session, "751").unwrap();
    let launches = w.launches().len();

    w.d.crash_and_restart();
    let deadline = Instant::now() + Duration::from_secs(10);
    let pid = loop {
        if let Some(p) = pid_of(&w, &id).await {
            break p;
        }
        assert!(
            Instant::now() < deadline,
            "no program listed after the restart: {:?}\n{}",
            w.d.agent(&id).await,
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(pid, 751, "another program");
    let (_, a) = w.d.agent(&id).await;
    assert_eq!(a.status, AgentStatus::Idle, "its status changed");
    assert_eq!(w.launches().len(), launches, "it was started again");
}
