//! Claude Code in a sandbox starts at the prompt: no trust dialog and no
//! bypass-permissions warning, so an agent started from a phone gets going.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::{ProjectSource, Request, Response};

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn claude_finds_its_projects_trusted_and_the_warning_accepted() {
    let d = Dine::start();
    let agent = d.new_agent(&["https://github.com/octocat/Hello-World", "--agent", SHELL]);
    d.wait_started(&agent).await;
    let added = Request::AddProject {
        workspace: agent.workspace.clone(),
        source: ProjectSource::Empty {
            name: "notes".into(),
        },
    };
    assert!(
        matches!(d.request(added).await, Response::Ok),
        "{}",
        d.log()
    );
    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let seen = t
        .run(r#"grep -c '"skipDangerousModePermissionPrompt": true' /etc/claude-code/managed-settings.json; node -e 'const p=require(process.env.HOME+"/.claude.json").projects; for (const k of ["/workspace","/workspace/Hello-World","/workspace/notes"]) console.log(k + " " + String(p[k] && p[k].hasTrustDialogAccepted))'"#)
        .await;
    assert!(seen.contains("\n1"), "the warning is pre-accepted: {seen}");
    assert!(
        seen.contains("/workspace true"),
        "several projects start the agent in /workspace: {seen}"
    );
    assert!(seen.contains("/workspace/Hello-World true"), "{seen}");
    assert!(
        seen.contains("/workspace/notes true"),
        "a project added later is trusted too: {seen}"
    );
}
