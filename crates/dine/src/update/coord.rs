//! One machine at a time: each machine tells the fleet, with its fleet log
//! sync, whether it is updating (a claim with an end) and how its last
//! update went. A machine starts only when no other holds a live claim and
//! the last one to update finished a while ago; two that claimed at once
//! both see both claims after one sync, and only the first goes ahead.

use dine_proto::update::UpdateRecord;
use std::collections::BTreeMap;

/// How long a claim holds others back when its machine never finishes
/// (it died mid-update): a restart drains for up to 60 s, the health check
/// takes up to 2 minutes, and a rollback as much again.
pub const LEASE: u64 = 15 * 60;

/// How long after a machine updated the next one waits, so a build that
/// breaks soon after it starts is seen before it spreads.
pub const SETTLE: u64 = 2 * 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// `machine` is updating now.
    Updating { machine: String, commit: String },
    /// `machine` updated moments ago; others may go at `until`.
    Settling { machine: String, until: u64 },
}

/// Why `me` must wait, given what it knows of the other machines.
pub fn blocker(me: &str, others: &[UpdateRecord], now: u64) -> Option<Wait> {
    let others = || others.iter().filter(move |r| r.machine != me);
    if let Some((r, c)) = others()
        .filter_map(|r| r.claim.as_ref().map(|c| (r, c)))
        .find(|(_, c)| c.until > now)
    {
        return Some(Wait::Updating {
            machine: r.machine.clone(),
            commit: c.build.commit.clone(),
        });
    }
    others()
        .filter_map(|r| r.last.as_ref().map(|l| (r, l.at + SETTLE)))
        .filter(|(_, until)| *until > now)
        .max_by_key(|(_, until)| *until)
        .map(|(r, until)| Wait::Settling {
            machine: r.machine.clone(),
            until,
        })
}

/// Of the live claims, the one that goes ahead: the earliest, then the
/// lowest machine id, the same answer on every machine.
pub fn first_claim(records: &[UpdateRecord], now: u64) -> Option<&str> {
    records
        .iter()
        .filter_map(|r| r.claim.as_ref().map(|c| (c.since, r.machine.as_str(), c)))
        .filter(|(_, _, c)| c.until > now)
        .min_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)))
        .map(|(_, m, _)| m)
}

/// Whether `commit` failed its health check on any machine.
pub fn bad_anywhere(records: &[UpdateRecord], commit: &str) -> bool {
    records.iter().any(|r| r.bad.iter().any(|b| b == commit))
}

/// Keeps the newest record of each machine but `me`, whose record only
/// it writes.
pub fn merge(known: &mut BTreeMap<String, UpdateRecord>, me: &str, incoming: Vec<UpdateRecord>) {
    for r in incoming {
        if r.machine == me {
            continue;
        }
        match known.get(&r.machine) {
            Some(k) if k.at >= r.at => {}
            _ => {
                known.insert(r.machine.clone(), r);
            }
        }
    }
}
