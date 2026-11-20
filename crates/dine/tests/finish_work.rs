//! dine never types into an agent's conversation on its own. Finished work
//! left unpushed and a turn an error cut short are notices: shown on the
//! agent (the bar above its terminal) and in its owner's bell, with the
//! words the owner may send. Nothing reaches the agent until its owner
//! sends it. Against the stand-in `msb`, with the real `dine-guest git
//! unpushed`.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};
use common::guest_bin;
use dine_proto::{AgentId, AgentStatus, Request, Response};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

async fn up(extra: &[(&str, &str)]) -> (World, AgentId) {
    let mut env: Vec<(String, String)> = [
        ("DINE_WATCHDOG_MS", "100"),
        ("DINE_MESSAGES_MS", "100"),
        ("DINE_UNPUSHED_AFTER_MS", "0"),
        ("DINE_UNPUSHED_OWNER_MS", "3000"),
        ("DINE_TURN_ERROR_BACKOFF_MS", "100"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    env.push(("DINE_TEST_GUEST".into(), guest_bin().display().to_string()));
    env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let w = World::start_with(env);
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    (w, id)
}

fn session(w: &World, id: &AgentId, ext: &str) -> PathBuf {
    w.guest(id).join(format!("run/sessions/{id}{ext}"))
}

fn set_status(w: &World, id: &AgentId, status: &str) {
    std::fs::write(session(w, id, ".status"), status).unwrap();
}

/// Waits `long` and checks that dine typed nothing into the agent and
/// queued nothing for it.
async fn nothing_typed(w: &World, id: &AgentId, long: Duration) {
    tokio::time::sleep(long).await;
    let text = common::keystrokes(&typed(w, id));
    assert_eq!(text, "", "dine typed into the agent on its own");
    assert_eq!(queued(w, id).await, 0, "dine queued a message on its own");
}

/// Messages queued for the agent, delivered or not.
async fn queued(w: &World, id: &AgentId) -> usize {
    match w.d.request(Request::Messages { agent: id.clone() }).await {
        Response::Messages { messages } => messages.len(),
        other => panic!("{other:?}"),
    }
}

/// What the owner sends from the notice's button.
async fn owner_sends(w: &World, id: &AgentId, text: &str) {
    let r =
        w.d.request(Request::SendMessage {
            agent: id.clone(),
            text: text.into(),
            now: false,
        })
        .await;
    assert!(matches!(r, Response::MessageQueued { .. }), "{r:?}");
}

fn typed(w: &World, id: &AgentId) -> String {
    String::from_utf8_lossy(&std::fs::read(session(w, id, ".typed")).unwrap_or_default())
        .into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=alice",
            "-c",
            "user.email=alice@example.com",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

async fn until(what: &str, w: &World, mut ok: impl AsyncFnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while !ok().await {
        assert!(
            Instant::now() < deadline,
            "{what}: {:?}\n{}",
            w.events(),
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn needs_you(w: &World) -> Vec<String> {
    match w.d.request(Request::Inbox).await {
        Response::Inbox { items } => items
            .into_iter()
            .filter(|i| i.notice.kind == dine_proto::notify::EventKind::NeedsInput)
            .map(|i| i.notice.text)
            .collect(),
        other => panic!("{other:?}"),
    }
}

/// The project gets a remote with main pushed, and a subagent's worktree
/// with a finished, committed branch nobody merged or pushed.
fn leave_a_finished_worktree(w: &World, id: &AgentId) -> PathBuf {
    let project = w.guest(id).join("workspace/widget");
    let remote = w.msb.join("widget-remote.git");
    git(&w.msb, &["init", "-q", "--bare", remote.to_str().unwrap()]);
    git(
        &project,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&project, &["push", "-q", "origin", "main"]);
    let tree = project.join(".claude/worktrees/agent-1");
    git(
        &project,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "tree-lines",
            tree.to_str().unwrap(),
        ],
    );
    std::fs::write(tree.join("tree.txt"), "tree lines\n").unwrap();
    git(&tree, &["add", "tree.txt"]);
    git(&tree, &["commit", "-q", "-m", "tree lines"]);
    project
}

/// The incident: the owner's agent asks its owner a question ("Push to PR
/// #19?") and waits, while its sandbox holds a finished branch on no
/// remote. dine shows the work on the agent and tells the owner, once, and
/// types nothing into the conversation; the agent waits for its owner. Only
/// when the owner asks it to push does it hear of it.
#[tokio::test(flavor = "multi_thread")]
async fn unpushed_work_is_a_notice_and_nothing_is_typed_into_a_waiting_agent() {
    let (w, id) = up(&[]).await;
    set_status(&w, &id, "working");
    until("working", &w, async || {
        w.d.agent(&id).await.1.status == AgentStatus::Working
    })
    .await;
    let project = leave_a_finished_worktree(&w, &id);
    set_status(&w, &id, "needs_input");
    until("shown on the agent", &w, async || {
        w.d.agent(&id)
            .await
            .1
            .unpushed
            .is_some_and(|u| u.contains("tree-lines"))
    })
    .await;
    let shown = w.d.agent(&id).await.1.unpushed.unwrap();
    assert!(shown.contains("1 finished branch not pushed"), "{shown}");
    until("the owner told", &w, async || {
        needs_you(&w).await.iter().any(|t| t.contains("tree-lines"))
    })
    .await;
    nothing_typed(&w, &id, Duration::from_secs(4)).await;
    assert_eq!(w.d.agent(&id).await.1.status, AgentStatus::NeedsInput);
    assert_eq!(
        needs_you(&w)
            .await
            .iter()
            .filter(|t| t.contains("tree-lines"))
            .count(),
        1,
        "the owner was told more than once of the same branch"
    );
    // Idle instead of waiting: the same, nothing typed.
    set_status(&w, &id, "idle");
    nothing_typed(&w, &id, Duration::from_secs(2)).await;

    // The owner asks it to push (the notice's button): now it hears.
    owner_sends(&w, &id, "Integrate and push your finished work now.").await;
    until("the owner's request typed in", &w, async || {
        typed(&w, &id).contains("Integrate and push")
    })
    .await;
    git(&project, &["push", "-q", "origin", "tree-lines"]);
    until("cleared once pushed", &w, async || {
        w.d.agent(&id).await.1.unpushed.is_none()
    })
    .await;
}

/// What Claude Code 2.1.324 shows after a turn the API refused.
const REFUSED: &str = "● Reading the test file\n\n  ⎿  API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\",\"message\":\"invalid x-api-key\"}}\n\n╭────────────────────────────────╮\n│ >                              │\n╰────────────────────────────────╯\n  ? for shortcuts\n";

/// A turn the API cut short: shown on the agent as cut short, with what
/// "Ask it to continue" sends, and told to its owner; nothing is typed.
/// Asked, it hears; working again, the notice is gone.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_cut_short_by_a_401_is_a_notice_and_nothing_is_typed() {
    let (w, id) = up(&[]).await;
    set_status(&w, &id, "working");
    until("working", &w, async || {
        w.d.agent(&id).await.1.status == AgentStatus::Working
    })
    .await;
    std::fs::write(session(&w, &id, ".screen"), REFUSED).unwrap();
    set_status(&w, &id, "idle");
    until("shown as cut short", &w, async || {
        w.d.agent(&id).await.1.cut_short.is_some()
    })
    .await;
    let c = w.d.agent(&id).await.1.cut_short.unwrap();
    assert!(c.why.contains("API Error: 401"), "{c:?}");
    assert!(c.prompt.contains("Continue"), "{c:?}");
    until("the owner told", &w, async || {
        needs_you(&w)
            .await
            .iter()
            .any(|t| t.contains("API Error: 401"))
    })
    .await;
    nothing_typed(&w, &id, Duration::from_secs(4)).await;

    owner_sends(&w, &id, &c.prompt).await;
    until("the owner's continue typed in", &w, async || {
        typed(&w, &id).contains(&c.prompt)
    })
    .await;
    set_status(&w, &id, "working");
    until("the notice gone once it works", &w, async || {
        w.d.agent(&id).await.1.cut_short.is_none()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_finished_is_not_cut_short() {
    let (w, id) = up(&[]).await;
    set_status(&w, &id, "working");
    until("working", &w, async || {
        w.d.agent(&id).await.1.status == AgentStatus::Working
    })
    .await;
    std::fs::write(
        session(&w, &id, ".screen"),
        "● Fixed the 401 handling in the client and pushed it.\n\n│ > │\n",
    )
    .unwrap();
    set_status(&w, &id, "idle");
    nothing_typed(&w, &id, Duration::from_millis(2500)).await;
    assert!(w.d.agent(&id).await.1.cut_short.is_none());
}

/// The API refused the agent while dined was restarting: the dined that
/// comes back shows it cut short, and types nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_cut_short_while_dined_was_down_is_a_notice_after_it_comes_back() {
    let (mut w, id) = up(&[]).await;
    set_status(&w, &id, "working");
    until("working", &w, async || {
        w.d.agent(&id).await.1.status == AgentStatus::Working
    })
    .await;
    w.d.crash();
    std::fs::write(session(&w, &id, ".screen"), REFUSED).unwrap();
    set_status(&w, &id, "idle");
    w.d.come_back();
    until("shown as cut short", &w, async || {
        w.d.agent(&id).await.1.cut_short.is_some()
    })
    .await;
    nothing_typed(&w, &id, Duration::from_secs(3)).await;
}
