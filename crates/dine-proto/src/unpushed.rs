//! Work in a sandbox's git repositories that is on no remote: local commits
//! nothing pushed and uncommitted changes. dine-guest reports it; dined
//! treats it as untrusted.

use serde::{Deserialize, Serialize};

/// At most this many repositories are reported.
pub const MAX_REPOS: usize = 50;
/// At most this many branches are reported per repository.
pub const MAX_BRANCHES: usize = 50;
/// At most this many worktrees with uncommitted changes per repository.
pub const MAX_DIRTY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Report {
    #[serde(default)]
    pub repos: Vec<Repo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Repo {
    /// The directory name under the root.
    #[serde(default)]
    pub name: String,
    /// Absolute path of the repository's main worktree.
    #[serde(default)]
    pub path: String,
    /// Local branches holding commits that are on no remote-tracking branch.
    #[serde(default)]
    pub branches: Vec<Branch>,
    /// The main worktree and each linked worktree with uncommitted changes.
    #[serde(default)]
    pub dirty: Vec<Dirty>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Branch {
    /// The branch name, or `detached at <7-char sha>` for a linked worktree
    /// on a detached HEAD.
    #[serde(default)]
    pub name: String,
    /// Commits on it that are on no remote-tracking branch. Always above 0.
    #[serde(default)]
    pub commits: u32,
    /// Full sha of the tip.
    #[serde(default)]
    pub tip: String,
    /// Committer time of the tip, Unix ms.
    #[serde(default)]
    pub tip_ms: u64,
    /// Path of the linked worktree that has it checked out; `None` for the
    /// main worktree or when no worktree has it.
    #[serde(default)]
    pub worktree: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Dirty {
    /// Path of the worktree.
    #[serde(default)]
    pub worktree: String,
    #[serde(default)]
    pub branch: Option<String>,
    /// Changed and untracked (not ignored) files.
    #[serde(default)]
    pub files: u32,
    /// Newest mtime, Unix ms, among those files that exist; when none
    /// exists (only deletions), the mtime of the worktree's git index file.
    #[serde(default)]
    pub newest_ms: u64,
}
