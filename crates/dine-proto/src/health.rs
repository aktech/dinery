//! What `dine-guest health` reports about a sandbox and its sessions, for
//! dined's watchdog. It comes from the guest, so dined treats it as
//! untrusted: an agent can only misreport its own sandbox.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestHealth {
    /// The guest kernel's boot id: kills are counted within one boot.
    #[serde(default)]
    pub boot: String,
    /// Processes the guest kernel killed for want of memory since it booted,
    /// oldest first, as far back as its log still goes.
    #[serde(default)]
    pub oom_kills: Vec<OomKill>,
    /// Each session asked about, by id.
    #[serde(default)]
    pub sessions: BTreeMap<String, SessionHealth>,
    /// The build of dine-guest installed in the guest: the SHA-256 of its
    /// binary, hex. None from an older dine-guest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OomKill {
    /// The kernel log's own sequence number: it only grows within a boot.
    pub seq: u64,
    pub pid: i32,
    /// The killed process's command name, as the kernel logged it.
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionHealth {
    /// A session server answers on the id's socket. False means whatever
    /// ran there is gone without having reported an exit.
    pub server: bool,
    /// The program's pid, while it runs.
    #[serde(default)]
    pub pid: Option<i32>,
    /// Its exit code, once it exited.
    #[serde(default)]
    pub exit: Option<i32>,
    /// How long since the program last printed anything or a hook reported.
    #[serde(default)]
    pub quiet_ms: Option<u64>,
    /// CPU time every process in the program's session has used so far.
    #[serde(default)]
    pub cpu_ms: Option<u64>,
    /// The build of dine-guest its server runs (see `GuestHealth::guest`).
    /// None from an older one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
    /// Work its program left running: every process the session started
    /// (it carries `DINE_SESSION`) besides the program itself and its MCP
    /// servers, as "pid command line". Not empty: ending the session would
    /// cut it off. None from an older dine-guest: not known, so busy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy: Option<Vec<String>>,
    /// CPU time the processes of `busy` have used so far. None from an
    /// older dine-guest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_cpu_ms: Option<u64>,
    /// Bytes the processes of `busy` have written so far, to files, pipes
    /// or terminals (`wchar`). None from an older dine-guest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_io: Option<u64>,
}

/// The `Probed` frame's payload: the session server's own view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    pub quiet_ms: u64,
    pub pid: Option<i32>,
    pub exit: Option<i32>,
    /// The build of dine-guest the server runs. None from an older one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<String>,
}
