//! How often one machine installs updates: at most one build per
//! `min_gap_secs`, and not while someone types into a terminal, for at
//! most `max_wait_secs` (docs/deploy.md). Every install restarts dined.

use dine_proto::update::UpdateSettings;

/// Seconds without terminal input that count as a pause in typing.
pub const QUIET_INPUT: u64 = 60;

/// Why an installable build waits, and until when (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    /// This machine updated less than `min_gap_secs` ago.
    Gap { until: u64 },
    /// Someone typed into a terminal within `QUIET_INPUT`; it goes ahead
    /// anyway at `until`.
    Typing { until: u64 },
}

/// Whether a build that is otherwise ready waits. `last_update`: when this
/// machine last ended an update, kept or put back. `ready_since`: when the
/// build was first ready to install. `last_input`: the last keystroke sent
/// to any attached terminal. All Unix seconds.
pub fn hold(
    s: &UpdateSettings,
    last_update: Option<u64>,
    ready_since: u64,
    last_input: Option<u64>,
    now: u64,
) -> Option<Hold> {
    if let Some(until) = last_update.map(|at| at + s.min_gap_secs)
        && now < until
    {
        return Some(Hold::Gap { until });
    }
    let until = ready_since + s.max_wait_secs;
    let typing = last_input.is_some_and(|at| now < at + QUIET_INPUT);
    (typing && now < until).then_some(Hold::Typing { until })
}
