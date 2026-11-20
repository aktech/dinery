//! Sharing a workflow or a schedule with other people of the fleet.

use serde::{Deserialize, Serialize};

/// One person (an email) or everyone ([`crate::profile::EVERYONE`]) a
/// workflow or schedule is shared with: to see and run it, and with
/// `edit`, to change it too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct With {
    pub who: String,
    #[serde(default)]
    pub edit: bool,
}

/// What one person may do with an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    None,
    /// See and run it.
    Run,
    /// See, run, change and remove it.
    Edit,
}

/// What the person kept under `key` may do with an item kept under
/// `owner` (both `Profile::person_key`) and shared with `shared`.
pub fn access(owner: &str, shared: &[With], key: &str) -> Access {
    if owner == key {
        return Access::Edit;
    }
    shared
        .iter()
        .filter(|w| w.who == crate::profile::EVERYONE || w.who == key)
        .map(|w| match w.edit {
            true => Access::Edit,
            false => Access::Run,
        })
        .max()
        .unwrap_or(Access::None)
}

/// `shared` checked: emails as the fleet compares them, each once.
pub fn check(shared: Vec<With>) -> Result<Vec<With>, String> {
    if shared.len() > crate::profile::MAX_USERS {
        return Err("shared with too many people".into());
    }
    let mut out: Vec<With> = Vec::new();
    for w in shared {
        let who = match w.who.trim() {
            crate::profile::EVERYONE => crate::profile::EVERYONE.to_owned(),
            e => crate::profile::normalize_email(e).map_err(|e| e.to_string())?,
        };
        match out.iter_mut().find(|o| o.who == who) {
            Some(o) => o.edit |= w.edit,
            None => out.push(With { who, edit: w.edit }),
        }
    }
    Ok(out)
}
