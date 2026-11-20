//! How much memory sandboxes may hold in all. Each sandbox's unit may use
//! its guest memory plus the VM's own overhead (`units::Limits`), and the
//! sum over live sandboxes never passes what the host can back: its memory
//! (or the cgroup limit dine runs under, when lower) less a reserve for
//! dined and the host. A sandbox that would pass it is refused before
//! anything boots, so the host never runs into the OOM killer, which would
//! otherwise pick a VM.

use crate::resize::size;
use crate::units::Limits;
use dine_proto::SandboxState;

/// Sets the reserve, as a size like `4096M`.
pub const RESERVE_ENV: &str = "DINE_MEMORY_RESERVE";
/// Sets the memory counted as the host's, as a size like `16384M`,
/// instead of what the host has (tests whose stand-in VMs use none).
pub const CAP_ENV: &str = "DINE_MEMORY_CAP";

/// What sandboxes may hold on this host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    /// The host's memory, or the cgroup limit dine runs under when lower.
    pub cap_mib: u32,
    /// Kept for dined and the host.
    pub reserve_mib: u32,
}

impl Budget {
    /// The budget under `cap_mib`, keeping `reserve` (`RESERVE_ENV`'s text)
    /// or by default a tenth of the cap, at least 1 GiB.
    pub fn new(cap_mib: u32, reserve: Option<&str>) -> Budget {
        let reserve_mib = reserve
            .and_then(|r| r.trim().strip_suffix('M')?.parse().ok())
            .unwrap_or((cap_mib / 10).max(1024));
        Budget {
            cap_mib,
            reserve_mib,
        }
    }

    /// This host's budget now.
    pub fn of_host(disk_dir: &std::path::Path) -> Budget {
        let cap = std::env::var(CAP_ENV)
            .ok()
            .and_then(|c| c.trim().strip_suffix('M')?.parse().ok())
            .unwrap_or_else(|| crate::resize::machine(disk_dir).memory_mib);
        Budget::new(cap, std::env::var(RESERVE_ENV).ok().as_deref())
    }

    /// What sandboxes may hold in all.
    pub fn available_mib(&self) -> u32 {
        self.cap_mib.saturating_sub(self.reserve_mib)
    }

    /// The most guest memory one sandbox could get with nothing else
    /// running: what a new sandbox's default size never passes.
    pub fn most_for_one(&self) -> u32 {
        self.available_mib()
            .saturating_sub(crate::units::VM_OVERHEAD_MIB)
    }

    /// What a sandbox of `memory_mib` holds: its unit's limit.
    pub fn cost(memory_mib: u32) -> u32 {
        Limits::for_memory(memory_mib).max_mib
    }

    /// Whether one more sandbox of `memory_mib` fits next to `holders`,
    /// the live sandboxes and what each holds; if not, why, in the app's
    /// words, naming each holder, heaviest first, and the idle ones that
    /// could be paused to make room.
    pub fn admit(&self, machine: &str, holders: &[Holder], memory_mib: u32) -> Result<(), String> {
        let want = Budget::cost(memory_mib);
        let held = holders
            .iter()
            .map(|h| h.reserved_mib)
            .fold(0, u32::saturating_add);
        let free = self.available_mib().saturating_sub(held);
        if want <= free {
            return Ok(());
        }
        let used: u32 = holders.iter().filter_map(|h| h.used_mib).sum();
        let mut by_size: Vec<&Holder> = holders.iter().collect();
        by_size.sort_by_key(|h| std::cmp::Reverse(h.reserved_mib));
        let list: Vec<String> = by_size
            .iter()
            .map(|h| {
                let used = h
                    .used_mib
                    .map_or("not measured yet".into(), |u| format!("uses {}", size(u)));
                let idle = if h.idle { ", idle" } else { "" };
                format!(
                    "{} ({}) holds {}, {used}{idle}",
                    h.sandbox,
                    h.name,
                    size(h.reserved_mib)
                )
            })
            .collect();
        let idle: Vec<&str> = by_size
            .iter()
            .filter(|h| h.idle)
            .map(|h| h.sandbox.as_str())
            .collect();
        let offer = match idle.as_slice() {
            [] => "Stop a sandbox or choose less memory.".to_owned(),
            ids => format!(
                "Pause idle ones to free their memory (dine pause {}; they resume on their own when needed), stop a sandbox, or choose less memory.",
                ids.join(" ")
            ),
        };
        Err(format!(
            "{machine} cannot back a sandbox of {} (it needs {} with the VM's own): running sandboxes hold {} of the {} it can give them ({} of memory, less {} kept for the host) and use {} now. {}. {offer}",
            size(memory_mib),
            size(want),
            size(held),
            size(self.available_mib()),
            size(self.cap_mib),
            size(self.reserve_mib),
            size(used),
            list.join("; "),
        ))
    }
}

/// A live sandbox and what admission counts it as holding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holder {
    /// Its id, as `dine` commands take it.
    pub sandbox: String,
    /// Its projects or name, for people.
    pub name: String,
    /// See `crate::memory::reserved`.
    pub reserved_mib: u32,
    /// Its working set now, when measured.
    pub used_mib: Option<u32>,
    /// It could be paused now to give its memory back.
    pub idle: bool,
}

/// Whether a sandbox in `state` holds memory.
pub fn holds_memory(state: SandboxState) -> bool {
    matches!(
        state,
        SandboxState::Running | SandboxState::Restarting | SandboxState::Creating
    )
}

/// What sandboxes in these (state, memory MiB) hold in all.
pub fn committed(sandboxes: impl IntoIterator<Item = (SandboxState, u32)>) -> u32 {
    sandboxes
        .into_iter()
        .filter(|(s, _)| holds_memory(*s))
        .map(|(_, m)| Budget::cost(m))
        .fold(0, u32::saturating_add)
}
