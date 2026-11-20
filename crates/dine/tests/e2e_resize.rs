//! Resizing a real sandbox: live inside the limits it booted with, else a
//! restart on its own disk that resumes the agent.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::{Request, Resize, ResizeHow, ResizePlan, Response, WorkspaceId};

async fn ask(d: &Dine, req: Request) -> ResizePlan {
    match d.request(req).await {
        Response::ResizePlan { plan } => plan,
        other => panic!("unexpected {other:?}\n{}", d.log()),
    }
}

async fn plan(d: &Dine, ws: &WorkspaceId, resize: Resize) -> ResizePlan {
    let workspace = ws.clone();
    ask(d, Request::ResizePlan { workspace, resize }).await
}

async fn resize(d: &Dine, ws: &WorkspaceId, resize: Resize) -> ResizePlan {
    let workspace = ws.clone();
    ask(d, Request::Resize { workspace, resize }).await
}

fn number(out: &str, key: &str) -> u64 {
    // The last match: the typed command line echoes the key too.
    out.rsplit(key)
        .next()
        .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no {key} in {out:?}"))
}

const PROBE: &str = "echo cpus=$(nproc) mem=$(awk '/MemTotal/ {print int($2/1024)}' /proc/meminfo) disk=$(df -m --output=size / | tail -1 | tr -d ' ') up=$(cut -d. -f1 /proc/uptime) shell=$PPID";

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn cpus_memory_and_disk_change_live_and_the_agent_keeps_running() {
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", SHELL]);
    let ws = agent.workspace.clone();
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let before = t.run(PROBE).await;
    assert_eq!(number(&before, "cpus="), 2, "{before}");
    // A new sandbox gets a 20 GB disk; df shows a little less for the filesystem.
    let disk = number(&before, "disk=");
    assert!((19_000..=20_480).contains(&disk), "a 20 GB disk: {before}");
    let (w, _) = d.agent(&agent).await;
    assert_eq!(w.policy.disk_mib, Some(20_480));

    let want = Resize {
        cpus: Some(3),
        memory_mib: Some(1536),
        disk_mib: Some(22_528),
    };
    let dry = String::from_utf8(
        d.cli(&[
            "set",
            ws.as_str(),
            "--cpus",
            "3",
            "--memory",
            "1536M",
            "--disk",
            "22G",
            "--dry-run",
        ])
        .stdout,
    )
    .unwrap();
    assert!(dry.contains("Applies live"), "{dry}");
    assert!(dry.contains("This machine has"), "{dry}");
    let p = plan(&d, &ws, want).await;
    assert_eq!((p.how, &p.refused), (ResizeHow::Live, &None), "{p:?}");

    let done = resize(&d, &ws, want).await;
    assert_eq!(done.how, ResizeHow::Live);
    let (w, _) = d.agent(&agent).await;
    assert_eq!(w.state, dine_proto::SandboxState::Running, "no restart");
    assert_eq!(
        (w.policy.cpus, w.policy.memory_mib, w.policy.disk_mib),
        (3, 1536, Some(22_528))
    );

    // The guest converges in the background: CPUs and memory blocks come online.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let after = loop {
        let out = t.run(PROBE).await;
        if number(&out, "cpus=") == 3 && number(&out, "mem=") > 1400 {
            break out;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "never converged: {out}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    };
    println!("before: {}\nafter: {}", before.trim(), after.trim());
    assert!(
        number(&after, "disk=") > number(&before, "disk=") + 1500,
        "the disk grew: {after}"
    );
    assert_eq!(
        number(&after, "shell="),
        number(&before, "shell="),
        "the same agent process answers: {after}"
    );
    assert!(
        number(&after, "up=") >= number(&before, "up="),
        "no reboot: {after}"
    );

    // Less is live too.
    let back = resize(
        &d,
        &ws,
        Resize {
            cpus: Some(1),
            memory_mib: Some(1024),
            disk_mib: None,
        },
    )
    .await;
    assert_eq!(back.how, ResizeHow::Live);
    // A disk never shrinks.
    let shrink = plan(
        &d,
        &ws,
        Resize {
            disk_mib: Some(20_480),
            ..Resize::default()
        },
    )
    .await;
    assert!(shrink.refused.unwrap().contains("only grows"));
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn past_its_boot_limits_a_sandbox_restarts_and_the_agent_resumes() {
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", SHELL]);
    let ws = agent.workspace.clone();
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    t.run("touch /home/dine/kept-across-resize").await;
    drop(t);

    // A sandbox from before boot maxima booted with only what it had.
    let ok = std::process::Command::new("msb")
        .args([
            "modify",
            &ws.sandbox_name(),
            "--max-cpus",
            "2",
            "--max-memory",
            "1024M",
            "--next-start",
        ])
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let workspace = ws.clone();
    assert_eq!(d.request(Request::Stop { workspace }).await, Response::Ok);
    let workspace = ws.clone();
    assert_eq!(d.request(Request::Start { workspace }).await, Response::Ok);
    d.wait_restarted(&agent).await;

    let four = Resize {
        cpus: Some(4),
        ..Resize::default()
    };
    let p = plan(&d, &ws, four).await;
    assert_eq!(p.how, ResizeHow::Restart, "{p:?}");
    assert!(p.why.as_deref().unwrap_or("").contains("2 CPUs"), "{p:?}");
    assert_eq!(resize(&d, &ws, four).await.how, ResizeHow::Restart);
    d.wait_restarted(&agent).await;

    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let out = t
        .run(&format!("{PROBE}; ls /home/dine/kept-across-resize"))
        .await;
    assert_eq!(number(&out, "cpus="), 4, "{out}");
    assert!(
        out.contains("/home/dine/kept-across-resize"),
        "the disk survives: {out}"
    );

    // The restart booted it with the whole machine as its limits.
    let more = Resize {
        memory_mib: Some(1536),
        ..Resize::default()
    };
    assert_eq!(plan(&d, &ws, more).await.how, ResizeHow::Live);
}
