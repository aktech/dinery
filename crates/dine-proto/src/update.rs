//! Self-update: what a machine's dined checks for, what it runs, and what
//! it tells the fleet so only one machine updates at a time. See
//! docs/deploy.md.

use serde::{Deserialize, Serialize};

/// Which builds a machine follows: `edge` is every commit on `main` that
/// passed CI, `stable` the newest tagged release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    Edge,
    Stable,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Edge => "edge",
            Channel::Stable => "stable",
        }
    }
}

/// How a machine updates itself, kept in its `update.json`. Set by the
/// owner at the machine with `dine update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub channel: Channel,
    /// Seconds between checks.
    #[serde(default = "default_interval")]
    pub interval_secs: u64,
    /// Checks still run and show what is available; nothing is installed.
    #[serde(default)]
    pub paused: bool,
    /// The GitHub repository whose releases hold the builds.
    #[serde(default = "default_repo")]
    pub repo: String,
    /// The stored credential (`dine cred`) whose value is the GitHub token
    /// that reads the releases. None: no token, for a public repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cred: Option<String>,
    /// The GitHub API's address, for GitHub Enterprise or a mirror.
    #[serde(default = "default_api")]
    pub api: String,
    /// Seconds a machine waits after an update before it installs another,
    /// so pushes minutes apart restart dined at most once in that time.
    #[serde(default = "default_min_gap")]
    pub min_gap_secs: u64,
    /// The longest an update waits for terminal typing to pause, in seconds.
    #[serde(default = "default_max_wait")]
    pub max_wait_secs: u64,
}

fn default_interval() -> u64 {
    120
}
fn default_min_gap() -> u64 {
    120
}
fn default_max_wait() -> u64 {
    120
}
fn default_repo() -> String {
    "aktech/dinery".into()
}
fn default_api() -> String {
    "https://api.github.com".into()
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings {
            enabled: false,
            channel: Channel::Edge,
            interval_secs: default_interval(),
            min_gap_secs: default_min_gap(),
            max_wait_secs: default_max_wait(),
            paused: false,
            repo: default_repo(),
            cred: None,
            api: default_api(),
        }
    }
}

/// One build: the commit it was made from, and its place in `main`'s
/// history (the commit count), which only grows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Build {
    pub commit: String,
    pub serial: u64,
    #[serde(default)]
    pub version: String,
}

impl Build {
    pub fn short(&self) -> &str {
        self.commit.get(..10).unwrap_or(&self.commit)
    }
}

/// An update tried on a machine and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateEvent {
    pub at: u64,
    pub build: Build,
    pub ok: bool,
    /// In plain words: what was done, or why it was put back.
    pub detail: String,
}

/// A machine updating now. Others wait while it holds this, until `until`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub build: Build,
    pub since: u64,
    pub until: u64,
}

/// What one machine tells the fleet about its updates. The newest (`at`)
/// record of each machine wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateRecord {
    /// The machine's id.
    pub machine: String,
    #[serde(default)]
    pub name: String,
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Claim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<UpdateEvent>,
    /// Commits that failed their health check here; no machine installs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bad: Vec<String>,
    /// The build this machine runs.
    #[serde(default)]
    pub running: Build,
}

/// `dine update --status` and Settings > Machines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub settings: UpdateSettings,
    pub running: Build,
    /// The binary the answering dined runs from.
    #[serde(default)]
    pub exe: String,
    /// Why this machine cannot update itself, if it cannot (how it was installed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<u64>,
    /// The last check's error, in plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The newest verified build on the channel, when it is newer than this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<Build>,
    /// Why the available build is not being installed now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Claim>,
    /// Newest first.
    #[serde(default)]
    pub history: Vec<UpdateEvent>,
    /// The other machines, as this one last heard from them.
    #[serde(default)]
    pub fleet: Vec<UpdateRecord>,
    /// The app's WebSockets through the sign-in proxy (LAN-open), since
    /// dined started. `None`: LAN-open is off, or an older dined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lan: Option<LanStats>,
}

/// The app's WebSockets on LAN-open since dined started, for the deploy
/// gate: the app open before a restart must come back after it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanStats {
    /// Open now.
    pub open: u64,
    /// Taken (handshake done), since dined started.
    pub accepted: u64,
    /// Refused after their Origin was allowed (no or a wrong proxy secret).
    pub refused: u64,
}
