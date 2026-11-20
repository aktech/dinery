//! Watches that turn what a machine sees into notices: its own memory
//! running out, and the fleet's other machines going quiet and coming back.

use crate::usage::Group;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const HIGH_PCT: u32 = 90;
/// Below this, high memory is over and may be told again.
const RECOVERED_PCT: u32 = 80;
const HIGH_SAMPLES: u32 = 2;
const QUIET_MS: u64 = 3_600_000;
/// A machine that has not answered for this long is offline.
pub const OFFLINE_AFTER_MS: u64 = 3 * 60_000;

/// Memory in use, in percent: of dine's cgroup cap when it has one, else
/// of the whole machine.
pub fn memory_used_pct(group: Option<Group>, meminfo: Option<(u32, u32)>) -> Option<u32> {
    let pct = |used: u32, total: u32| {
        (total > 0).then(|| (u64::from(used) * 100 / u64::from(total)) as u32)
    };
    match (group, meminfo) {
        (
            Some(Group {
                memory_mib,
                cap_mib: Some(cap),
                ..
            }),
            _,
        ) => pct(memory_mib, cap),
        (_, Some((total, available))) => pct(total.saturating_sub(available), total),
        _ => None,
    }
}

/// Whether to tell about low memory: after two high samples in a row, once,
/// and not again until memory recovered, nor within an hour.
#[derive(Debug, Clone, Default)]
pub struct Pressure {
    high_samples: u32,
    told: bool,
    last_told_ms: Option<u64>,
}

impl Pressure {
    pub fn observe(&mut self, used_pct: u32, now_ms: u64) -> bool {
        if used_pct < RECOVERED_PCT {
            self.high_samples = 0;
            self.told = false;
            return false;
        }
        if used_pct < HIGH_PCT {
            self.high_samples = 0;
            return false;
        }
        self.high_samples += 1;
        let quiet = self
            .last_told_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < QUIET_MS);
        if self.told || quiet || self.high_samples < HIGH_SAMPLES {
            return false;
        }
        self.told = true;
        self.last_told_ms = Some(now_ms);
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Not answered since `since_ms`.
    Offline { since_ms: u64 },
    /// Answers again after being offline since `since_ms`.
    Back { since_ms: u64 },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    last_ok_ms: u64,
    /// Set once it was told offline.
    offline_since: Option<u64>,
}

/// Which machines answer, and which were told offline, kept across restarts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presence {
    machines: BTreeMap<String, Seen>,
}

impl Presence {
    pub fn answered(&mut self, id: &str, now_ms: u64) -> Option<Change> {
        let s = self.machines.entry(id.to_owned()).or_default();
        s.last_ok_ms = now_ms;
        s.offline_since
            .take()
            .map(|since_ms| Change::Back { since_ms })
    }

    pub fn missed(&mut self, id: &str, now_ms: u64) -> Option<Change> {
        let s = self.machines.entry(id.to_owned()).or_insert(Seen {
            last_ok_ms: now_ms,
            offline_since: None,
        });
        if s.offline_since.is_some() || now_ms.saturating_sub(s.last_ok_ms) < OFFLINE_AFTER_MS {
            return None;
        }
        s.offline_since = Some(s.last_ok_ms);
        Some(Change::Offline {
            since_ms: s.last_ok_ms,
        })
    }
}

/// The machine that tells about `about`: the lowest id of the others, so
/// the owners hear it once, not from every machine.
pub fn reporter<'a>(fleet: &'a [String], about: &str) -> Option<&'a str> {
    fleet
        .iter()
        .filter(|m| *m != about)
        .min()
        .map(String::as_str)
}

/// How long before a connection's token expires its person is told.
pub const EXPIRY_WARN_SECS: u64 = 7 * 86_400;

/// What to tell of a token's end date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Expiry {
    /// It expires within `EXPIRY_WARN_SECS`.
    Soon,
    Expired,
}

/// Which connection tokens' end dates were told of, by credential name:
/// the end date and what was told of it. Kept across restarts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expiries {
    told: BTreeMap<String, (u64, Expiry)>,
}

impl Expiries {
    /// What is due at `now` (Unix seconds) for `tokens` (credential name,
    /// end date): each token is told of once a week before it expires and
    /// once when it has, per end date, so a token connected again with a
    /// new one is told of again. Remembers what it returns; forgets the
    /// tokens no longer listed.
    pub fn due(&mut self, tokens: &[(String, u64)], now: u64) -> Vec<(String, u64, Expiry)> {
        self.told
            .retain(|name, _| tokens.iter().any(|(n, _)| n == name));
        let mut out = Vec::new();
        for (name, ends) in tokens {
            let now_is = if now >= *ends {
                Expiry::Expired
            } else if ends - now <= EXPIRY_WARN_SECS {
                Expiry::Soon
            } else {
                continue;
            };
            let was = self.told.get(name).filter(|(e, _)| e == ends).map(|t| t.1);
            if was == Some(now_is) || was == Some(Expiry::Expired) {
                continue;
            }
            self.told.insert(name.clone(), (*ends, now_is));
            out.push((name.clone(), *ends, now_is));
        }
        out
    }
}
