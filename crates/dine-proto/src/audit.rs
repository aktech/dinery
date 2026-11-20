//! A sandbox's audit log: every request dined made for it with a
//! credential the sandbox never holds (a cluster, a cloud account), or
//! refused.

use serde::{Deserialize, Serialize};

/// The most entries `SandboxAudit` returns: the newest.
pub const MAX_AUDIT: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix seconds.
    pub at: u64,
    /// "kubernetes", "aws", "gcp", "azure".
    pub service: String,
    /// The credential's vault name.
    pub credential: String,
    /// What was asked: a Kubernetes verb, an API action.
    pub action: String,
    /// What it was asked of, in plain words ("pods in dev").
    pub resource: String,
    /// The path asked, for the curious.
    #[serde(default)]
    pub path: String,
    /// The service's answer, if it was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Why dine refused it, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}
