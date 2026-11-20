use crate::common;
use common::Dine;

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn new_agent_runs_unprivileged_in_a_terminal_that_survives_detach() {
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", "sh -c 'echo ready-$(id -un); cat'"]);
    d.wait_started(&agent).await;

    let mut t = d.attach(&agent).await;
    t.until("ready-dine").await;
    t.type_str("hello\r").await;
    t.until("hello\r\nhello").await;
    drop(t);

    let mut again = d.attach(&agent).await;
    again.until("ready-dine").await;
    again.until("hello\r\nhello").await;

    let ls = String::from_utf8(d.cli(&["ls"]).stdout).unwrap();
    assert!(ls.contains(&agent.to_string()), "{ls}");
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn agent_keeps_running_when_dined_crashes() {
    let mut d = Dine::start();
    let agent = d.new_agent(&["--agent", "sh -c 'echo before-crash; cat'"]);
    d.wait_started(&agent).await;
    d.attach(&agent).await.until("before-crash").await;

    d.crash_and_restart();

    let mut t = d.attach(&agent).await;
    t.until("before-crash").await;
    t.type_str("after\r").await;
    t.until("after\r\nafter").await;
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn git_repo_is_cloned_inside_the_sandbox_and_is_the_agent_cwd() {
    let d = Dine::start();
    let agent = d.new_agent(&[
        "https://github.com/octocat/Hello-World",
        "--agent",
        "sh -c 'pwd; ls; git log --oneline | wc -l; cat'",
    ]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("/workspace/Hello-World").await;
    t.until("README").await;
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn stop_then_start_resumes_the_agent() {
    let d = Dine::start();
    let agent = d.new_agent(&[
        "--agent",
        "sh -c 'echo boot-$(cut -c1-8 /proc/sys/kernel/random/boot_id)-end; cat'",
    ]);
    d.wait_started(&agent).await;
    let boot_id = |screen: &str| {
        screen
            .split("boot-")
            .nth(1)
            .and_then(|r| r.split("-end").next())
            .map(str::to_owned)
    };
    let mut first = d.attach(&agent).await;
    first.until("-end").await;
    let before = boot_id(&first.screen).unwrap();
    drop(first);

    let ws = agent.workspace.to_string();
    d.cli(&["stop", &ws]);
    d.cli(&["start", &ws]);
    d.wait_started(&agent).await;

    let mut t = d.attach(&agent).await;
    t.until("-end").await;
    let after = boot_id(&t.screen).unwrap();
    assert_ne!(before, after, "the sandbox did not reboot");
    t.type_str("resumed\r").await;
    t.until("resumed\r\nresumed").await;
}
