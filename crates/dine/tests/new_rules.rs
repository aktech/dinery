//! A sandbox made before dine changed its secret rules gets the new ones:
//! before it next boots, or, while it runs, by a restart once its agents are
//! idle. A working agent is never interrupted, and the restarted agent
//! resumes its own conversation. Against the stand-in `msb` of
//! `common::fake`, which keeps saved and active rules as msb does.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};
use dine_proto::{AgentId, Request, Response, SandboxState};
use std::path::PathBuf;
use std::time::{Duration, Instant};

async fn up() -> (World, AgentId) {
    up_with("300", "300").await
}

/// Agents must be quiet for `quiet` ms before their sandbox restarts, and
/// need not be once the change has waited `deadline` ms.
async fn up_with(quiet: &str, deadline: &str) -> (World, AgentId) {
    let w = World::start_with(vec![
        ("DINE_RULES_QUIET_MS".into(), quiet.into()),
        ("DINE_RULES_DEADLINE_MS".into(), deadline.into()),
    ]);
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    (w, id)
}

fn vm(w: &World, id: &AgentId) -> PathBuf {
    w.msb.join("vms").join(id.workspace.sandbox_name())
}

fn session(w: &World, id: &AgentId, ext: &str) -> PathBuf {
    w.guest(id).join(format!("run/sessions/{id}{ext}"))
}

/// Gives the VM the rules dine made before placeholders could pass to any
/// host: saved, and the ones it runs with when `running`.
fn make_old(w: &World, id: &AgentId, running: bool) {
    let files: &[&str] = if running {
        &["saved", "active"]
    } else {
        &["saved"]
    };
    for f in files {
        let path = vm(w, id).join(f);
        let rules = std::fs::read_to_string(&path).unwrap();
        assert!(rules.contains("passthrough=*"), "{rules}");
        std::fs::write(&path, rules.replace(",passthrough=*", "")).unwrap();
    }
}

fn active_rules(w: &World, id: &AgentId) -> String {
    std::fs::read_to_string(vm(w, id).join("active")).unwrap()
}

async fn until(what: &str, w: &World, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while !ok() {
        assert!(
            Instant::now() < deadline,
            "{what}: {:?}\n{}",
            w.events(),
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn new_rules(w: &World, id: &AgentId) -> bool {
    w.d.agent(id).await.0.new_rules
}

/// The positions of the last modify that sets the new rules and the start
/// after it.
fn applied_then_started(w: &World, id: &AgentId) -> Option<(usize, usize)> {
    let events = w.events();
    let name = id.workspace.sandbox_name();
    let start = events.iter().rposition(|e| e == &format!("start {name}"))?;
    let modify = events[..start]
        .iter()
        .rposition(|e| e.starts_with(&format!("modify {name} ")) && e.contains("passthrough=*"))?;
    Some((modify, start))
}

#[tokio::test]
async fn a_running_sandbox_with_old_rules_restarts_once_idle_and_resumes() {
    let (mut w, id) = up().await;
    std::fs::write(session(&w, &id, ".status"), "working").unwrap();
    make_old(&w, &id, true);
    let started = w.events().len();
    w.d.restart();
    w.wait_running(&id).await;
    let deadline = Instant::now() + Duration::from_secs(40);
    while !new_rules(&w, &id).await {
        assert!(Instant::now() < deadline, "never marked: {}", w.d.log());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Working, for much longer than the quiet time and the deadline: left alone.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let (ws, _) = w.d.agent(&id).await;
    assert_eq!(ws.state, SandboxState::Running);
    assert!(ws.new_rules);
    assert!(
        !w.events()[started..]
            .iter()
            .any(|e| e.starts_with("start ")),
        "a working agent's sandbox was restarted: {:?}",
        w.events()
    );
    assert!(!active_rules(&w, &id).contains("passthrough=*"));

    // Idle: restarted with the new rules, the agent on its own conversation.
    std::fs::remove_file(session(&w, &id, ".status")).unwrap();
    until("restarted with the new rules", &w, || {
        applied_then_started(&w, &id).is_some_and(|(_, s)| s >= started)
    })
    .await;
    until("its agent resumed", &w, || {
        w.launches().len() == 2 && w.launches()[1].contains("--resume")
    })
    .await;
    w.wait_running(&id).await;
    assert!(active_rules(&w, &id).contains("passthrough=*"));
    assert!(!new_rules(&w, &id).await);
    assert!(
        !w.events()[started..]
            .iter()
            .any(|e| e.starts_with("restore ")),
        "restarted on its own disk, not rebuilt: {:?}",
        w.events()
    );
    let log = w.d.log();
    assert!(!log.contains("placeholder-test-value"), "{log}");
}

#[tokio::test]
async fn a_stopped_sandbox_with_old_rules_gets_the_new_ones_before_it_boots() {
    let (w, id) = up().await;
    let r =
        w.d.request(Request::Stop {
            workspace: id.workspace.clone(),
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
    make_old(&w, &id, false);
    let before = w.events().len();
    let r =
        w.d.request(Request::Start {
            workspace: id.workspace.clone(),
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
    w.wait_running(&id).await;
    let (modify, start) = applied_then_started(&w, &id).expect("new rules before the boot");
    assert!(modify >= before && start > modify, "{:?}", w.events());
    assert!(active_rules(&w, &id).contains("passthrough=*"));
}

#[tokio::test]
async fn a_sandbox_with_the_current_rules_is_not_restarted() {
    let (mut w, id) = up().await;
    let before = w.events().len();
    w.d.restart();
    w.wait_running(&id).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!new_rules(&w, &id).await);
    let after = &w.events()[before..];
    assert!(
        !after
            .iter()
            .any(|e| e.starts_with("start ") || e.starts_with("modify ")),
        "{after:?}"
    );
}

/// Restarts dined with the sandbox on old rules and its agent in `status`,
/// and waits for the restart that applies the new ones.
async fn restarted_while(w: &mut World, id: &AgentId, status: &str) -> usize {
    std::fs::write(session(w, id, ".status"), status).unwrap();
    make_old(w, id, true);
    let started = w.events().len();
    w.d.restart();
    until("restarted with the new rules", w, || {
        applied_then_started(w, id).is_some_and(|(_, s)| s >= started)
    })
    .await;
    started
}

// An agent whose requests were refused by the old rules stops and waits
// for someone: exactly the sandbox that needs the new rules.
#[tokio::test]
async fn an_agent_waiting_for_input_gets_the_new_rules_and_is_shown_cut_short() {
    let (mut w, id) = up().await;
    restarted_while(&mut w, &id, "needs_input").await;
    until("its agent resumed", &w, || {
        w.launches().len() == 2 && w.launches()[1].contains("--resume")
    })
    .await;
    w.wait_running(&id).await;
    assert!(active_rules(&w, &id).contains("passthrough=*"));
    assert!(!new_rules(&w, &id).await);
    let typed = || {
        String::from_utf8_lossy(&std::fs::read(session(&w, &id, ".typed")).unwrap_or_default())
            .into_owned()
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let cut = loop {
        if let Some(c) = w.d.agent(&id).await.1.cut_short {
            break c;
        }
        assert!(
            Instant::now() < deadline,
            "never shown cut short\n{}",
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(cut.prompt.contains("new credential rules"), "{cut:?}");
    assert!(
        cut.prompt.contains("Continue where you left off"),
        "{cut:?}"
    );
    assert_eq!(
        common::keystrokes(&typed()),
        "",
        "dine typed into the agent on its own"
    );
}

#[tokio::test]
async fn past_the_deadline_the_change_does_not_wait_for_quiet() {
    // An hour of quiet would never come in this test; the deadline does.
    let (mut w, id) = up_with("3600000", "500").await;
    restarted_while(&mut w, &id, "needs_input").await;
    w.wait_running(&id).await;
    assert!(active_rules(&w, &id).contains("passthrough=*"));
}

/// What the app shows a sandbox waits for before its restart for new
/// rules, once it names `what`.
async fn waits_for(w: &World, id: &AgentId, what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        let why = w.d.agent(id).await.0.new_rules_wait;
        if let Some(y) = why.filter(|y| y.contains(what)) {
            return y;
        }
        assert!(
            Instant::now() < deadline,
            "never said it waits for {what}: {}",
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// An idle agent whose session runs something the restart must not cut off
/// keeps its sandbox waiting, and the app says what: here a process agy
/// leaves running. The wait survives dined restarts, and once nothing
/// runs the sandbox restarts with the new rules and the agent resumes its
/// own conversation.
#[tokio::test]
async fn a_restart_for_new_rules_says_what_it_waits_for_and_happens_once_that_ends() {
    let (mut w, id) = up().await;
    std::fs::write(
        session(&w, &id, ".busy"),
        "4242 node /usr/local/bin/build-watch\n",
    )
    .unwrap();
    make_old(&w, &id, true);
    let started = w.events().len();
    w.d.restart();
    w.wait_running(&id).await;
    let why = waits_for(&w, &id, "build-watch").await;
    assert!(why.contains("work running"), "{why}");
    // Across another dined restart it still waits, and says so.
    w.d.restart();
    w.wait_running(&id).await;
    waits_for(&w, &id, "build-watch").await;
    assert!(
        !w.events()[started..]
            .iter()
            .any(|e| e.starts_with("start ")),
        "restarted with work running: {:?}",
        w.events()
    );
    assert!(
        w.d.log().contains("its restart for new rules waits"),
        "{}",
        w.d.log()
    );

    std::fs::remove_file(session(&w, &id, ".busy")).unwrap();
    until("restarted with the new rules", &w, || {
        applied_then_started(&w, &id).is_some_and(|(_, s)| s >= started)
    })
    .await;
    until("its agent resumed", &w, || {
        w.launches().last().is_some_and(|l| l.contains("--resume"))
    })
    .await;
    w.wait_running(&id).await;
    let (ws, _) = w.d.agent(&id).await;
    assert!(!ws.new_rules && ws.new_rules_wait.is_none());
}
