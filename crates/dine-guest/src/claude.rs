//! Claude Code's own config in the agent's home. Project folders are marked
//! trusted, so an agent started from a phone never waits at the trust
//! dialog: the sandbox is the boundary, not the folder.

use std::io;
use std::path::Path;

pub fn trust(home: &Path, projects: &[&str]) -> io::Result<()> {
    let path = home.join(".claude.json");
    let mut config: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(s) => serde_json::from_str(&s)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let root = config
        .as_object_mut()
        .ok_or_else(|| io::Error::other("~/.claude.json is not a JSON object"))?;
    let all = root
        .entry("projects")
        .or_insert_with(|| serde_json::json!({}));
    let all = all
        .as_object_mut()
        .ok_or_else(|| io::Error::other("projects in ~/.claude.json is not an object"))?;
    for p in projects {
        let entry = all
            .entry(p.to_string())
            .or_insert_with(|| serde_json::json!({}));
        if let Some(e) = entry.as_object_mut() {
            e.insert("hasTrustDialogAccepted".into(), true.into());
        }
    }
    let tmp = path.with_extension("json.dine-tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&config)?)?;
    std::fs::rename(&tmp, &path)
}

/// Whether a Claude Code Notification hook's input (its JSON on stdin)
/// asks the user something. Claude also notifies when a task finishes,
/// after sign-in, when it sits idle and when an auto-update fails; none
/// of those needs the user.
pub fn notification_needs_input(hook: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(hook) else {
        return false;
    };
    matches!(
        v["notification_type"].as_str(),
        Some(
            "permission_prompt"
                | "worker_permission_prompt"
                | "agent_needs_input"
                | "elicitation_dialog"
        )
    )
}
