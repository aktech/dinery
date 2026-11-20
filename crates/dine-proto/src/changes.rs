//! What changed in a project inside a sandbox: files, commits and whether
//! they are pushed. dine-guest reports it; dined treats it as untrusted.

use serde::{Deserialize, Serialize};

/// At most this many changed files are reported.
pub const MAX_FILES: usize = 500;
/// The most recent commits reported.
pub const MAX_COMMITS: usize = 20;
/// The largest diff of one file returned to a client.
pub const MAX_DIFF: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectChanges {
    pub name: String,
    /// The checked-out branch, or `None` when detached.
    pub branch: Option<String>,
    /// The branch it pushes to, like `origin/main`.
    pub upstream: Option<String>,
    /// Commits not on the upstream yet, and upstream commits not here.
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<ChangedFile>,
    /// True when there were more than `MAX_FILES` changed files.
    pub more_files: bool,
    pub commits: Vec<Commit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub status: FileStatus,
    /// For a rename, where it came from.
    pub from: Option<String>,
    /// Lines added and removed against the last commit; `None` for binary files.
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub hash: String,
    pub subject: String,
    pub author: String,
    /// Unix seconds.
    pub time: u64,
    /// Whether the upstream branch has it. False when there is no upstream.
    pub pushed: bool,
}
