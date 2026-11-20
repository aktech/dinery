//! Bare agents: a sandbox that gets nothing of the owner's agent profile
//! (no instruction files, skills, memory, plugins or MCP servers, no git
//! identity), only what was granted to it, and whose output is untrusted.

use serde::{Deserialize, Serialize};

/// What a bare sandbox was granted beyond the strict defaults. Its
/// presence (`Some(Bare)`) is what makes a sandbox bare.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bare {
    /// Its agents may tell the owner things with `dine notify`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notify: bool,
}

/// The git identity a bare sandbox commits as: no person's.
pub const GIT_NAME: &str = "dine bare agent";
/// On the reserved `.invalid` top-level domain (RFC 2606): no one's mailbox.
pub const GIT_EMAIL: &str = "bare-agent@dine.invalid";

/// Why a bare sandbox may not start other agents.
pub const NO_DELEGATE: &str = "a bare agent may not start other agents";

/// Why a bare sandbox not granted notifications may not send one.
pub const NO_NOTIFY: &str = "a bare agent may not notify you unless it was allowed to";
