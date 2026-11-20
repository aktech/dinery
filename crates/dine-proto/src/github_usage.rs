//! `GithubUsage`: where a GitHub token's hourly limit went. Every call with
//! a person's GitHub token counts against one limit (5,000 REST calls an
//! hour, and 5,000 GraphQL points), shared by dine, the person's agents and
//! their own tools.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// The machine that answered.
    #[serde(default)]
    pub machine: String,
    /// dined's own calls in the last hour.
    #[serde(default)]
    pub dine: Vec<DineCalls>,
    /// Each sandbox's calls to api.github.com in the last hour, from the
    /// network audit log.
    #[serde(default)]
    pub sandboxes: Vec<SandboxCalls>,
    /// Each GitHub credential's limits now.
    #[serde(default)]
    pub limits: Vec<Limit>,
}

/// dined's calls in the last hour from one source with one credential.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DineCalls {
    /// What asked: `repo-list`, `identity`, `avatar`, `pr-feed`, `update`...
    pub source: String,
    /// The credential's id, or `anonymous` for a call without a token.
    pub credential: String,
    /// Requests that reached GitHub.
    pub calls: u64,
    /// Of those, answered 304 (unchanged): free against the limit.
    #[serde(default)]
    pub not_modified: u64,
    /// Not sent: the limit was used up or nearly.
    #[serde(default)]
    pub held: u64,
}

/// One sandbox's calls to api.github.com in the last hour.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxCalls {
    pub sandbox: String,
    /// HTTP requests the audit log read.
    #[serde(default)]
    pub requests: u64,
    /// Connections opened, for traffic the log saw only as connections.
    #[serde(default)]
    pub connections: u64,
}

/// One GitHub credential's limits, from GitHub's `/rate_limit` (which does
/// not count against them).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    pub credential: String,
    #[serde(default)]
    pub core: Option<Bucket>,
    #[serde(default)]
    pub graphql: Option<Bucket>,
    /// Why the limits could not be read.
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bucket {
    pub limit: u64,
    pub remaining: u64,
    pub used: u64,
    /// Unix seconds.
    pub reset: u64,
}
