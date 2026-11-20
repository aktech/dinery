//! What an agent changed in its project, as the app sees it.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::changes::FileStatus;
use dine_proto::{Request, Response};

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn the_app_sees_changed_files_their_diff_commits_and_push_status() {
    let d = Dine::start();
    let agent = d.new_agent(&["https://github.com/octocat/Hello-World", "--agent", SHELL]);
    d.wait_started(&agent).await;
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    t.run("echo 'a line from the agent' >> README && git -c user.name=t -c user.email=t@example.com commit -qam 'Agent commit' && echo 'work in progress' > NOTES.md && echo more >> README")
        .await;

    let projects = match d
        .request(Request::Changes {
            workspace: agent.workspace.clone(),
        })
        .await
    {
        Response::Changes { projects } => projects,
        other => panic!("{other:?}\n{}", d.log()),
    };
    assert_eq!(projects.len(), 1, "{projects:?}");
    let p = &projects[0];
    assert_eq!(p.name, "Hello-World");
    assert_eq!(p.upstream.as_deref(), Some("origin/master"), "{p:?}");
    assert_eq!(p.ahead, 1, "one commit is not pushed: {p:?}");
    assert_eq!(p.commits[0].subject, "Agent commit");
    assert!(
        !p.commits[0].pushed && p.commits[1].pushed,
        "{:?}",
        p.commits
    );
    let status = |path: &str| p.files.iter().find(|f| f.path == path).map(|f| f.status);
    assert_eq!(
        status("README"),
        Some(FileStatus::Modified),
        "{:?}",
        p.files
    );
    assert_eq!(status("NOTES.md"), Some(FileStatus::Untracked));

    let diff = |path: &str| {
        d.request(Request::Diff {
            workspace: agent.workspace.clone(),
            project: "Hello-World".into(),
            path: path.into(),
        })
    };
    match diff("README").await {
        Response::Diff { text } => assert!(text.contains("+more"), "{text}"),
        other => panic!("{other:?}"),
    }
    match diff("NOTES.md").await {
        Response::Diff { text } => assert!(text.contains("+work in progress"), "{text}"),
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(diff("/etc/passwd").await, Response::Error { .. }),
        "only changed files can be diffed"
    );
}
