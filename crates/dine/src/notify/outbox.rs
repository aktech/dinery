//! The outbox: every delivery is saved here before it is attempted and
//! marked once it went out, so a restart neither loses nor repeats one.
//! A delivery's key is its notice's id, channel and person, so the same
//! happening added twice (after a restart, or from two machines) is kept
//! once.
//!
//! Email is paced per address: the first goes out at once; anything more
//! within [`MAIL_GAP_MS`] waits and goes together as one digest, and no
//! address gets more than [`MAILS_PER_HOUR`] emails an hour (later ones
//! wait and join the next digest).

use crate::fsutil::write_private;
use dine_proto::notify::{Channel, Notice};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// The least time between two emails to one address.
pub const MAIL_GAP_MS: u64 = 60_000;
pub const MAILS_PER_HOUR: usize = 12;
const HOUR_MS: u64 = 3_600_000;
/// Delivered and abandoned entries are kept this long, so a late duplicate
/// is still recognised.
pub const KEEP_MS: u64 = 7 * 24 * HOUR_MS;
/// An email that has not gone out after this long is given up.
pub const GIVE_UP_MS: u64 = 24 * HOUR_MS;
/// A push older than this is no longer news.
pub const PUSH_STALE_MS: u64 = 30 * 60_000;
/// The most undelivered entries; past it the oldest are dropped.
pub const MAX_PENDING: usize = 2000;
/// The most notices in one digest.
pub const MAX_DIGEST: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Pending,
    Sent { at_ms: u64 },
    GaveUp { at_ms: u64, why: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    pub subject: String,
    pub channel: Channel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    pub notice: Notice,
    pub created_ms: u64,
    pub attempts: u32,
    /// Not tried again before this.
    pub next_ms: u64,
    #[serde(flatten)]
    pub state: State,
}

impl Entry {
    pub fn new(
        notice: Notice,
        subject: &str,
        channel: Channel,
        address: Option<String>,
        now_ms: u64,
    ) -> Entry {
        Entry {
            key: format!("{}|{}|{subject}", notice.id, channel.slug()),
            subject: subject.to_owned(),
            channel,
            address,
            notice,
            created_ms: now_ms,
            attempts: 0,
            next_ms: now_ms,
            state: State::Pending,
        }
    }

    fn pending(&self) -> bool {
        self.state == State::Pending
    }
}

/// What to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Batch {
    /// One in-app or push delivery.
    One(Box<Entry>),
    /// One email to `address`: a single notice, or a digest of several.
    Mail {
        address: String,
        entries: Vec<Entry>,
    },
    /// Emails for the machine that sends them, as soon as possible.
    Relay(Vec<Entry>),
}

impl Batch {
    pub fn keys(&self) -> Vec<String> {
        match self {
            Batch::One(e) => vec![e.key.clone()],
            Batch::Mail { entries, .. } | Batch::Relay(entries) => {
                entries.iter().map(|e| e.key.clone()).collect()
            }
        }
    }
}

pub struct Outbox {
    path: PathBuf,
    entries: Vec<Entry>,
}

impl Outbox {
    /// The saved outbox. One that cannot be read is moved aside, never
    /// silently replaced.
    pub fn open(path: &Path) -> Outbox {
        let entries = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                let aside = path.with_extension("bad");
                tracing::error!(
                    "{} cannot be read ({e}); moved to {}",
                    path.display(),
                    aside.display()
                );
                let _ = std::fs::rename(path, &aside);
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Outbox {
            path: path.into(),
            entries,
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn save(&self) -> std::io::Result<()> {
        write_private(&self.path, &serde_json::to_vec(&self.entries)?)
    }

    /// Adds the entries not already here, saved before this returns.
    /// Returns how many were new.
    pub fn add(&mut self, new: Vec<Entry>, now_ms: u64) -> std::io::Result<usize> {
        let mut known: HashSet<String> = self.entries.iter().map(|e| e.key.clone()).collect();
        let before = self.entries.len();
        for e in new {
            if known.insert(e.key.clone()) {
                self.entries.push(e);
            }
        }
        let added = self.entries.len() - before;
        if added > 0 {
            self.prune(now_ms);
            self.save()?;
        }
        Ok(added)
    }

    fn prune(&mut self, now_ms: u64) {
        self.entries
            .retain(|e| e.pending() || now_ms.saturating_sub(e.created_ms) < KEEP_MS);
        let pending = self.entries.iter().filter(|e| e.pending()).count();
        if pending > MAX_PENDING {
            let mut drop = pending - MAX_PENDING;
            for e in self
                .entries
                .iter_mut()
                .filter(|e| e.state == State::Pending)
            {
                if drop == 0 {
                    break;
                }
                e.state = State::GaveUp {
                    at_ms: now_ms,
                    why: "too many notifications waiting".into(),
                };
                drop -= 1;
            }
        }
    }

    /// The emails sent to `address` within the last hour, by time.
    fn mailed(&self, address: &str, now_ms: u64) -> Vec<u64> {
        let mut at: Vec<u64> = self
            .entries
            .iter()
            .filter(|e| e.channel == Channel::Email && e.address.as_deref() == Some(address))
            .filter_map(|e| match e.state {
                State::Sent { at_ms } if now_ms.saturating_sub(at_ms) < HOUR_MS => Some(at_ms),
                _ => None,
            })
            .collect();
        at.sort();
        at.dedup();
        at
    }

    /// What is due at `now_ms`. `sends_mail`: this machine holds the mail
    /// password; otherwise email entries go to the machine that does.
    pub fn due(&self, now_ms: u64, sends_mail: bool) -> Vec<Batch> {
        let ready = |e: &&Entry| e.pending() && e.next_ms <= now_ms;
        let mut out: Vec<Batch> = self
            .entries
            .iter()
            .filter(ready)
            .filter(|e| e.channel != Channel::Email)
            .map(|e| Batch::One(Box::new(e.clone())))
            .collect();
        let mail: Vec<Entry> = self
            .entries
            .iter()
            .filter(ready)
            .filter(|e| e.channel == Channel::Email)
            .cloned()
            .collect();
        if !sends_mail {
            if !mail.is_empty() {
                out.push(Batch::Relay(mail));
            }
            return out;
        }
        let mut by_address: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
        for e in mail {
            if let Some(a) = e.address.clone() {
                by_address.entry(a).or_default().push(e);
            }
        }
        for (address, mut entries) in by_address {
            if self.next_mail_ms(&address, now_ms) > now_ms {
                continue;
            }
            entries.sort_by_key(|e| e.notice.at_ms);
            entries.truncate(MAX_DIGEST);
            out.push(Batch::Mail { address, entries });
        }
        out
    }

    /// When `address` may get its next email.
    pub fn next_mail_ms(&self, address: &str, now_ms: u64) -> u64 {
        let sent = self.mailed(address, now_ms);
        let gap = sent.last().map_or(0, |t| t + MAIL_GAP_MS);
        let cap = match sent.len() >= MAILS_PER_HOUR {
            true => sent[sent.len() - MAILS_PER_HOUR] + HOUR_MS,
            false => 0,
        };
        gap.max(cap)
    }

    /// When anything next falls due, if anything waits.
    pub fn next_due_ms(&self, now_ms: u64, sends_mail: bool) -> Option<u64> {
        self.entries
            .iter()
            .filter(|e| e.pending())
            .map(|e| match (&e.address, e.channel, sends_mail) {
                (Some(a), Channel::Email, true) => e.next_ms.max(self.next_mail_ms(a, now_ms)),
                _ => e.next_ms,
            })
            .min()
    }

    /// Records that these went out.
    pub fn sent(&mut self, keys: &[String], now_ms: u64) -> std::io::Result<()> {
        for e in self.entries.iter_mut().filter(|e| keys.contains(&e.key)) {
            e.state = State::Sent { at_ms: now_ms };
        }
        self.save()
    }

    /// Records a failed try: tried again later, or given up when
    /// `permanent`, after too many tries, or once no longer worth sending.
    pub fn failed(
        &mut self,
        keys: &[String],
        why: &str,
        permanent: bool,
        now_ms: u64,
    ) -> std::io::Result<()> {
        for e in self.entries.iter_mut().filter(|e| keys.contains(&e.key)) {
            e.attempts += 1;
            let age = now_ms.saturating_sub(e.created_ms);
            let stale = match e.channel {
                Channel::Push => age >= PUSH_STALE_MS || e.attempts >= 3,
                _ => age >= GIVE_UP_MS,
            };
            if permanent || stale {
                e.state = State::GaveUp {
                    at_ms: now_ms,
                    why: why.chars().take(300).collect(),
                };
            } else {
                e.next_ms = now_ms + backoff_ms(e.attempts);
            }
        }
        self.save()
    }
}

/// 30 s, 1, 2, 4 ... minutes, at most 30 minutes.
pub fn backoff_ms(attempts: u32) -> u64 {
    (15_000u64 << attempts.min(7)).min(30 * 60_000)
}
