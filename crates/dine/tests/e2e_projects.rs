//! Several projects and agents in one sandbox, changed while it runs.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::{AgentSpec, Harness, ProjectSource, Request, Response};

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn projects_and_agents_are_added_to_a_running_sandbox_without_a_restart() {
    let d = Dine::start();
    let agent = d.new_agent(&[
        "https://github.com/octocat/Hello-World",
        "https://github.com/octocat/Spoon-Knife",
        "--agent",
        SHELL,
    ]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    assert!(
        t.run("pwd").await.contains("/workspace\r\n"),
        "with several projects the agent starts in /workspace"
    );
    let ls = t.run("ls /workspace").await;
    assert!(
        ls.contains("Hello-World") && ls.contains("Spoon-Knife"),
        "{ls}"
    );
    let boot = t.run("cat /proc/sys/kernel/random/boot_id").await;

    let add = Request::AddProject {
        workspace: agent.workspace.clone(),
        source: ProjectSource::Git {
            url: "https://github.com/octocat/linguist".into(),
            branch: None,
        },
    };
    assert_eq!(d.request(add).await, Response::Ok);
    assert!(
        t.run("ls /workspace/linguist >/dev/null && echo cloned")
            .await
            .contains("cloned"),
        "the running agent sees the new project"
    );
    let empty = Request::AddProject {
        workspace: agent.workspace.clone(),
        source: ProjectSource::Empty {
            name: "notes".into(),
        },
    };
    assert_eq!(d.request(empty).await, Response::Ok);
    assert!(
        t.run("git -C /workspace/notes status >/dev/null && echo repo")
            .await
            .contains("repo")
    );

    let second = Request::AddAgent {
        workspace: agent.workspace.clone(),
        agent: AgentSpec {
            harness: Harness::Command {
                line: "sh -c 'echo second-agent; cat'".into(),
            },
            prompt: None,
        },
    };
    let second = match d.request(second).await {
        Response::Created { agent, .. } => agent,
        other => panic!("{other:?}"),
    };
    assert_eq!(second.index, 1);
    d.wait_started(&second).await;
    d.attach(&second).await.until("second-agent").await;

    let rm = Request::RemoveProject {
        workspace: agent.workspace.clone(),
        name: "Spoon-Knife".into(),
    };
    assert_eq!(d.request(rm).await, Response::Ok);
    assert!(!t.run("ls /workspace").await.contains("Spoon-Knife"));
    assert_eq!(
        t.run("cat /proc/sys/kernel/random/boot_id")
            .await
            .lines()
            .nth(1),
        boot.lines().nth(1),
        "no restart happened"
    );
    let (w, _) = d.agent(&agent).await;
    assert_eq!(w.projects, vec!["Hello-World", "linguist", "notes"]);
    assert_eq!(w.agents.len(), 2);

    let bad = Request::AddProject {
        workspace: agent.workspace.clone(),
        source: ProjectSource::Git {
            url: "file:///etc".into(),
            branch: None,
        },
    };
    assert!(matches!(d.request(bad).await, Response::Error { .. }));
    let dup = Request::AddProject {
        workspace: agent.workspace.clone(),
        source: ProjectSource::Empty {
            name: "notes".into(),
        },
    };
    assert!(matches!(d.request(dup).await, Response::Error { .. }));
}
