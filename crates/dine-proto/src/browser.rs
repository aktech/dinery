//! Chrome profiles: a person's signed-in sessions in Chrome (its cookies and
//! local storage), kept sealed on the control plane, which a sandbox's
//! Chrome starts with when an agent is given one.

use crate::WorkspaceId;
use serde::{Deserialize, Serialize};

/// What anyone sees of a profile: never its cookies or storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChromeProfile {
    /// dine's name for it, which a rename keeps.
    #[serde(default)]
    pub id: String,
    /// The person's name for it: "Personal", "Work". Unique per person.
    pub name: String,
    /// The signed-in person it belongs to; `None`: made at a machine or
    /// from a device, with no person signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// An agent's changes (refreshed cookies) are not saved back.
    #[serde(default)]
    pub read_only: bool,
    /// The sites it holds a usable cookie for, without a leading dot, sorted.
    #[serde(default)]
    pub sites: Vec<String>,
    /// How many cookies it holds.
    #[serde(default)]
    pub cookies: u32,
    /// Of those, how many no sandbox can use: sealed with the keychain of
    /// the computer they were imported from.
    #[serde(default)]
    pub locked_cookies: u32,
    /// Its size in bytes.
    #[serde(default)]
    pub size: u64,
    pub created_ms: u64,
    pub updated_ms: u64,
}

/// One time a sandbox's Chrome had a profile: an agent's, or a sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileUse {
    pub profile: String,
    pub workspace: WorkspaceId,
    /// The name of the machine it ran on.
    pub machine: String,
    /// What used it: the agent's name, or "Sign-in" for a sign-in session.
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    pub started_ms: u64,
    /// When the sandbox stopped or was removed; `None` while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    /// Its changes were saved back to the profile at the end.
    #[serde(default)]
    pub saved: bool,
}

/// Longest profile name.
pub const MAX_NAME: usize = 40;

/// Why `name` cannot name a profile, if it cannot.
pub fn check_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("a Chrome profile needs a name".into());
    }
    if n != name {
        return Err("a Chrome profile's name cannot start or end with a space".into());
    }
    if n.chars().count() > MAX_NAME {
        return Err(format!(
            "a Chrome profile's name is at most {MAX_NAME} characters"
        ));
    }
    if n.chars().any(char::is_control) {
        return Err("a Chrome profile's name cannot hold control characters".into());
    }
    Ok(())
}

/// The sites of a profile that `net` keeps a sandbox from reaching, in
/// order. `*.example.com` in a list reaches every name under example.com.
pub fn blocked_sites(sites: &[String], net: &crate::Network) -> Vec<String> {
    let covers = |rule: &str, site: &str| match rule.strip_prefix("*.") {
        Some(base) => site.ends_with(&format!(".{base}")),
        None => rule.eq_ignore_ascii_case(site),
    };
    sites
        .iter()
        .filter(|s| match net.allowlist {
            true => !net.allow.iter().any(|r| covers(r, s)),
            false => net.deny.iter().any(|r| covers(r, s)),
        })
        .cloned()
        .collect()
}

/// Reads a list of Chrome profile names as it is now, or as it was kept
/// before an agent could have several: one name, or none (`null`).
pub fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Names {
        Many(Vec<String>),
        One(String),
        None(()),
    }
    Ok(match Option::<Names>::deserialize(d)? {
        Some(Names::Many(v)) => v,
        Some(Names::One(s)) => vec![s],
        Some(Names::None(())) | None => vec![],
    })
}
