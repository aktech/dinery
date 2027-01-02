//! Marking project folders as trusted in Claude Code's own config, so an
//! agent started from a phone never stops at the trust dialog.

use dine_guest::claude::trust;

fn home(tag: &str) -> std::path::PathBuf {
    let h = std::env::temp_dir().join(format!("dine-claude-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    std::fs::create_dir_all(&h).unwrap();
    h
}

fn config(h: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(h.join(".claude.json")).unwrap()).unwrap()
}

#[test]
fn trusts_each_project_and_keeps_everything_else() {
    let h = home("keep");
    std::fs::write(
        h.join(".claude.json"),
        r#"{"theme":"dark","projects":{"/workspace/a":{"allowedTools":["x"]}}}"#,
    )
    .unwrap();
    trust(&h, &["/workspace/a", "/workspace/b"]).unwrap();
    let c = config(&h);
    assert_eq!(c["theme"], "dark");
    assert_eq!(c["projects"]["/workspace/a"]["allowedTools"][0], "x");
    assert_eq!(
        c["projects"]["/workspace/a"]["hasTrustDialogAccepted"],
        true
    );
    assert_eq!(
        c["projects"]["/workspace/b"]["hasTrustDialogAccepted"],
        true
    );
}

#[test]
fn creates_the_config_when_there_is_none() {
    let h = home("new");
    trust(&h, &["/workspace/a"]).unwrap();
    assert_eq!(
        config(&h)["projects"]["/workspace/a"]["hasTrustDialogAccepted"],
        true
    );
}

#[test]
fn a_config_it_cannot_read_is_left_alone() {
    let h = home("bad");
    std::fs::write(h.join(".claude.json"), "{not json").unwrap();
    assert!(trust(&h, &["/workspace/a"]).is_err());
    assert_eq!(
        std::fs::read_to_string(h.join(".claude.json")).unwrap(),
        "{not json"
    );
}

/// Claude Code's Notification hook fires for many things. Only a question
/// to the user means needs input; an update failure, a finished task or a
/// sign-in notice never does.
#[test]
fn only_a_question_to_the_user_is_needs_input() {
    use dine_guest::claude::notification_needs_input;
    for t in [
        "permission_prompt",
        "agent_needs_input",
        "worker_permission_prompt",
        "elicitation_dialog",
    ] {
        let hook = format!(
            r#"{{"hook_event_name":"Notification","notification_type":"{t}","message":"x"}}"#
        );
        assert!(notification_needs_input(&hook), "{t}");
    }
    for t in [
        "idle_prompt",
        "auth_success",
        "agent_completed",
        "plugin_notification",
        "push_notification",
    ] {
        let hook = format!(
            r#"{{"hook_event_name":"Notification","notification_type":"{t}","message":"x"}}"#
        );
        assert!(!notification_needs_input(&hook), "{t}");
    }
    assert!(!notification_needs_input(
        r#"{"hook_event_name":"Notification","message":"Auto-update failed: no write permission to npm prefix"}"#
    ));
    assert!(!notification_needs_input("not json"));
}

/// Claude Code 2.1.352 hands its UserPromptSubmit hook a folded paste
/// wrapped in tags of its own (checked live): the prompt as pasted is what
/// proves a message was submitted, with what was typed around it.
#[test]
fn the_prompt_claude_code_took_is_what_was_pasted_without_its_tags() {
    use dine_guest::claude::submitted_prompt;
    let hook = |p: &str| {
        serde_json::json!({"hook_event_name": "UserPromptSubmit", "prompt": p}).to_string()
    };
    let text = "Check the widget module.\nThen push it.";
    let folded = "\n\n<pasted_content id=\"2d9a\">\nCheck the widget module.\nThen push it.\n</pasted_content id=\"2d9a\">\n";
    assert_eq!(
        dine_proto::prompt_hash(&submitted_prompt(&hook(folded)).unwrap()),
        dine_proto::prompt_hash(text)
    );
    let around = "see: \n\n<pasted_content id=\"7f3c\">\na\nb\nc\nd\ne\n</pasted_content id=\"7f3c\">\n\n thanks";
    assert_eq!(
        submitted_prompt(&hook(around))
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["see:", "a", "b", "c", "d", "e", "thanks"]
    );
    // Two pastes in one prompt, and a prompt typed as it is.
    let two = "<pasted_content id=\"7f3c\">\none\n</pasted_content id=\"7f3c\"> and <pasted_content id=\"7f3c\">\ntwo\n</pasted_content id=\"7f3c\">";
    assert_eq!(
        submitted_prompt(&hook(two))
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["one", "and", "two"]
    );
    assert_eq!(submitted_prompt(&hook("x\ny\nz")).unwrap(), "x\ny\nz");
    // A tag left open is text as typed.
    let open = "<pasted_content id=\"7f3c\">\nhalf";
    assert_eq!(submitted_prompt(&hook(open)).unwrap(), open);
    assert_eq!(submitted_prompt("not json"), None);
}
