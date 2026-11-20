//! The GitHub section: pull requests and issues that need the person, their
//! own open pull requests, and the ones on agents' branches. dined asks
//! GitHub with the stored token; only these summaries reach a client.

use serde::{Deserialize, Serialize};

/// One GitHub account's feed: one per stored GitHub credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// The credential's id, for `GithubPull`.
    pub credential: String,
    /// What a person calls the credential.
    pub name: String,
    /// The GitHub login the token belongs to. Empty until first fetched.
    pub login: String,
    /// The account's picture on https://avatars.githubusercontent.com/.
    #[serde(default)]
    pub avatar: String,
    /// Review requested, changes requested, failing checks, conflicts, new
    /// comments, mentions and assignments: most recent activity first.
    pub needs: Vec<Item>,
    /// Open pull requests the account opened, most recent activity first.
    pub mine: Vec<Item>,
    /// Open pull requests whose branch an agent on this machine has checked out.
    pub agents: Vec<Item>,
    /// When GitHub last answered (ms since the epoch); 0 if never.
    pub fetched_ms: u64,
    /// Why the last fetch failed, in plain words; the lists are the last good ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// GitHub's rate limit holds the next fetch until then (Unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limited_until: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Pull,
    Issue,
}

/// The combined state of a pull request's checks on its last commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Checks {
    #[default]
    None,
    Pending,
    Pass,
    Fail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    #[default]
    None,
    Required,
    Approved,
    ChangesRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mergeable {
    #[default]
    Unknown,
    Mergeable,
    Conflicting,
}

/// Why an item needs the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    ReviewRequested,
    ChangesRequested,
    ChecksFailing,
    Conflicts,
    NewComments,
    Mentioned,
    Assigned,
}

impl Reason {
    /// How a notification says it.
    pub fn label(self) -> &'static str {
        match self {
            Reason::ReviewRequested => "Your review is requested",
            Reason::ChangesRequested => "Changes requested",
            Reason::ChecksFailing => "Checks failing",
            Reason::Conflicts => "Merge conflicts",
            Reason::NewComments => "New review comments",
            Reason::Mentioned => "You were mentioned",
            Reason::Assigned => "Assigned to you",
        }
    }
}

/// A branch a pull request merges from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Head {
    /// "owner/name" of the repository holding the branch (a fork's own).
    pub repo: String,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    /// "owner/name".
    pub repo: String,
    pub number: u64,
    pub title: String,
    /// Its page on github.com.
    pub url: String,
    pub author: String,
    /// The repository owner's picture on https://avatars.githubusercontent.com/.
    #[serde(default)]
    pub avatar: String,
    /// GitHub's UTC timestamp of the last change.
    pub updated: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub checks: Checks,
    #[serde(default)]
    pub review: Review,
    #[serde(default)]
    pub mergeable: Mergeable,
    /// Pull requests only; absent when the head repository was deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<Head>,
    /// Empty unless it is in `needs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<Reason>,
    /// Someone else did something on it since the person last opened it here.
    #[serde(default)]
    pub fresh: bool,
    /// Unresolved review threads someone else wrote in since then.
    #[serde(default)]
    pub new_comments: u32,
}

/// One check run or commit status on a pull request's last commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub state: Checks,
    /// Where GitHub links its details; empty if none.
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub author: String,
    /// Markdown, as written: untrusted.
    pub body: String,
    pub at: String,
    #[serde(default)]
    pub url: String,
}

/// A review comment thread on a line of the diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub path: String,
    #[serde(default)]
    pub line: Option<u32>,
    pub resolved: bool,
    #[serde(default)]
    pub outdated: bool,
    pub comments: Vec<Comment>,
}

/// A submitted review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewInfo {
    pub author: String,
    pub state: Review,
    pub body: String,
    pub at: String,
}

/// One pull request in full, for its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pull {
    pub item: Item,
    /// "open", "closed" or "merged".
    pub state: String,
    /// Markdown, as written: untrusted.
    pub body: String,
    pub base: String,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
    pub checks: Vec<Check>,
    pub reviews: Vec<ReviewInfo>,
    pub threads: Vec<Thread>,
    /// The conversation's last comments, oldest first.
    pub comments: Vec<Comment>,
    /// The repository to clone to work on it (the head's, for a fork):
    /// `https://github.com/owner/name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clone_url: Option<String>,
}
