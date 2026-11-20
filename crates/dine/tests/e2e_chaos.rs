//! The chaos suite, real-VM half: the same faults as `chaos.rs` where they
//! need real microVMs (an OOM in the guest, a full guest disk, kill -9 of a
//! dined whose VMs run in systemd units of their own), against a dined with
//! a throwaway state directory on a machine with KVM. Run by
//! `scripts/chaos/run.sh <machine>`, which also removes anything left over.
//! Agents are the `SHELL` of `common`, so no credential is needed and every
//! check is a command typed into a real agent.

use crate::common;
use common::chaos::{Invariant, Scenario};
use common::{Dine, SHELL, Term};
use dine_proto::{AgentId, AgentStatus, SandboxState};
use std::time::{Duration, Instant};

const KEPT: &str = "/home/dine/kept-by-chaos";

/// A running sandbox whose agent wrote a file and runs a counter in the
/// background, so "kept running" is the same processes going on.
async fn up(d: &Dine) -> (AgentId, Term, String) {
    let id = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&id).await;
    let mut t = d.attach(&id).await;
    t.until("ready").await;
    t.run(&format!("echo intact > {KEPT}")).await;
    t.run(
        "nohup sh -c 'i=0; while :; do i=$((i+1)); echo $i > /home/dine/tick; sleep 0.2; done' >/dev/null 2>&1 &",
    )
    .await;
    let pid = agent_pid(&mut t).await;
    (id, t, pid)
}

/// The agent's own shell: the same one after a fault means it never restarted.
async fn agent_pid(t: &mut Term) -> String {
    let out = t.run("echo PID=$PPID").await;
    out.lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("PID=").map(str::to_owned))
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_else(|| panic!("no pid in {out:?}"))
}

/// A command run in the VM with `msb exec`, which works whatever the agent does.
fn guest(id: &AgentId, cmd: &str) -> String {
    let out = std::process::Command::new("msb")
        .args(["exec", &id.workspace.sandbox_name(), "--", "sh", "-c", cmd])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn tick(id: &AgentId) -> u64 {
    guest(id, "cat /home/dine/tick").trim().parse().unwrap_or(0)
}

fn files_intact(sc: &mut Scenario, id: &AgentId) {
    sc.checking(Invariant::FilesIntact);
    assert_eq!(guest(id, &format!("cat {KEPT}")).trim(), "intact");
}

/// The same agent shell answers, and its background work went on.
async fn kept_running(sc: &mut Scenario, d: &Dine, id: &AgentId, pid: &str, before: u64) {
    sc.checking(Invariant::KeepsRunning);
    let mut t = d.attach(id).await;
    assert_eq!(agent_pid(&mut t).await, pid, "the agent was restarted");
    let deadline = Instant::now() + Duration::from_secs(10);
    while tick(id) <= before {
        assert!(Instant::now() < deadline, "its background work stopped");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// dined says the sandbox runs and the agent is not working (it waits at
/// its prompt), with no failure message.
async fn status_truthful(sc: &mut Scenario, d: &Dine, id: &AgentId) {
    sc.checking(Invariant::StatusTruthful);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (w, a) = d.agent(id).await;
        let alive = std::process::Command::new("msb")
            .args(["exec", &id.workspace.sandbox_name(), "--", "true"])
            .status()
            .is_ok_and(|s| s.success());
        if w.state == SandboxState::Running && alive && a.status != AgentStatus::Starting {
            assert!(w.detail.is_none(), "{:?}", w.detail);
            return;
        }
        assert!(
            Instant::now() < deadline,
            "dined says {:?} {:?}, agent {:?}; VM answers: {alive}\n{}",
            w.state,
            w.detail,
            a.status,
            d.log()
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn dined_killed_again_and_again_mid_work() {
    let mut sc = Scenario::new(
        "real VMs: dined killed again and again mid-work",
        "kill -9 of dined three times while the agent's work runs",
    );
    let mut d = Dine::start();
    let (id, t, pid) = up(&d).await;
    drop(t);
    for _ in 0..3 {
        let before = tick(&id);
        d.crash();
        tokio::time::sleep(Duration::from_secs(2)).await;
        sc.checking(Invariant::KeepsRunning);
        assert!(tick(&id) > before, "the VM stopped with dined");
        d.come_back();
    }
    let before = tick(&id);
    status_truthful(&mut sc, &d, &id).await;
    kept_running(&mut sc, &d, &id, &pid, before).await;
    files_intact(&mut sc, &id);
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn dined_deployed_mid_work() {
    let mut sc = Scenario::new(
        "real VMs: dined deployed mid-work",
        "SIGTERM and restart of dined twice while the agent's work runs",
    );
    let mut d = Dine::start();
    let (id, t, pid) = up(&d).await;
    drop(t);
    for _ in 0..2 {
        d.restart();
    }
    let before = tick(&id);
    status_truthful(&mut sc, &d, &id).await;
    kept_running(&mut sc, &d, &id, &pid, before).await;
    files_intact(&mut sc, &id);
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn dined_killed_while_a_sandbox_is_created() {
    let mut sc = Scenario::new(
        "real VMs: dined killed while a sandbox is created",
        "kill -9 of dined right after dine new, while the VM boots",
    );
    let mut d = Dine::start();
    let id = d.new_agent(&["--agent", SHELL]);
    d.crash();
    d.come_back();
    sc.checking(Invariant::StatusTruthful);
    d.wait_started(&id).await;
    let mut t = d.attach(&id).await;
    t.until("ready").await;
    sc.checking(Invariant::Resumes);
    assert!(t.run("echo up-$((1+1))").await.contains("up-2"));
    status_truthful(&mut sc, &d, &id).await;
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn a_sandbox_runs_out_of_memory() {
    let mut sc = Scenario::new(
        "real VMs: a sandbox runs out of memory",
        "a process in a 1 GB sandbox takes 3 GB",
    );
    let d = Dine::start_with(vec![("DINE_SANDBOX_MEMORY".into(), "1024M".into())], |_| {});
    let (id, mut t, pid) = up(&d).await;
    // tail keeps a line with no end in memory: the guest's OOM killer ends it.
    let out = t
        .run("head -c 3000m /dev/zero | tail -c 1 >/dev/null; echo hog-exit=$?")
        .await;
    sc.checking(Invariant::KeepsRunning);
    assert!(out.contains("hog-exit="), "{out}");
    let before = tick(&id);
    kept_running(&mut sc, &d, &id, &pid, before).await;
    status_truthful(&mut sc, &d, &id).await;
    files_intact(&mut sc, &id);
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn a_sandbox_fills_its_disk() {
    let mut sc = Scenario::new(
        "real VMs: a sandbox fills its disk",
        "the agent writes until its disk is full, dined checkpoints, then the file is removed",
    );
    let mut d = Dine::start();
    let (id, mut t, pid) = up(&d).await;
    let out = t
        .run("dd if=/dev/zero of=/home/dine/fill bs=1M 2>&1 | tail -1; echo dd-done")
        .await;
    assert!(out.contains("dd-done"), "{out}");
    // A full disk: dined still answers and can be restarted.
    d.restart();
    let before = tick(&id);
    sc.checking(Invariant::KeepsRunning);
    assert!(d.workspaces().await.len() == 1);
    kept_running(&mut sc, &d, &id, &pid, before).await;
    status_truthful(&mut sc, &d, &id).await;
    files_intact(&mut sc, &id);
    let mut t = d.attach(&id).await;
    let out = t
        .run("rm -f /home/dine/fill; echo room > /home/dine/after && cat /home/dine/after")
        .await;
    assert!(out.contains("room"), "the disk never had room again: {out}");
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn a_stopped_sandbox_starts_after_dined_restarts() {
    let mut sc = Scenario::new(
        "real VMs: a stopped sandbox starts after dined restarts",
        "stop, kill -9 of dined, start",
    );
    let mut d = Dine::start();
    let (id, t, _) = up(&d).await;
    drop(t);
    let ws = id.workspace.to_string();
    d.cli(&["stop", &ws]);
    d.crash();
    d.come_back();
    d.cli(&["start", &ws]);
    sc.checking(Invariant::Resumes);
    d.wait_started(&id).await;
    let mut t = d.attach(&id).await;
    t.until("ready").await;
    status_truthful(&mut sc, &d, &id).await;
    files_intact(&mut sc, &id);
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/chaos/run.sh"]
async fn many_agents_at_once_near_the_memory_cap() {
    let mut sc = Scenario::new(
        "real VMs: many agents at once near the memory cap",
        "five sandboxes asked for at once where dined may back three, then kill -9 of dined",
    );
    let cap = dine::resize::machine(&std::env::temp_dir()).memory_mib;
    let cost = dine::admission::Budget::cost(512);
    let reserve = cap.saturating_sub(3 * cost + cost / 2);
    let mut d = Dine::start_with(
        vec![
            ("DINE_SANDBOX_MEMORY".into(), "512M".into()),
            ("DINE_MEMORY_RESERVE".into(), format!("{reserve}M")),
        ],
        |_| {},
    );
    let home = d.home.clone();
    let asks: Vec<_> = (0..5)
        .map(|_| {
            let home = home.clone();
            std::thread::spawn(move || {
                std::process::Command::new(common::BIN)
                    .args(["new", "--agent", SHELL, "--no-attach"])
                    .env("DINE_HOME", &home)
                    .stdin(std::process::Stdio::null())
                    .output()
                    .unwrap()
            })
        })
        .collect();
    let outs: Vec<_> = asks.into_iter().map(|t| t.join().unwrap()).collect();
    sc.checking(Invariant::StatusTruthful);
    let ids: Vec<AgentId> = outs
        .iter()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .last()
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        })
        .collect();
    for o in outs.iter().filter(|o| !o.status.success()) {
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.contains("cannot back"), "{err}");
    }
    assert_eq!(ids.len(), 3, "{outs:?}");
    for id in &ids {
        d.wait_started(id).await;
    }
    d.crash();
    d.come_back();
    for id in &ids {
        status_truthful(&mut sc, &d, id).await;
        sc.checking(Invariant::KeepsRunning);
        let mut t = d.attach(id).await;
        assert!(t.run("echo ok-$((2+2))").await.contains("ok-4"));
    }
}
