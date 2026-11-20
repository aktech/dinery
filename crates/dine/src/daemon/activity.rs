//! An agent's activity line on its way from the guest to the app. The guest
//! controls the line and how often it sends one, so dined cleans each line
//! and passes on at most one change per interval: a chatty terminal must
//! not flood phones. A change held back goes out once the interval ends.

use dine_proto::activity::clean;
use std::time::{Duration, Instant};

pub struct Feed {
    every: Duration,
    shown: Option<String>,
    sent_at: Option<Instant>,
    pending: Option<String>,
}

impl Feed {
    pub fn new(every: Duration) -> Feed {
        Feed {
            every,
            shown: None,
            sent_at: None,
            pending: None,
        }
    }

    /// A line from the guest. Returns the line to show now, if it is new and
    /// the interval allows; otherwise the newest line waits for `flush`.
    /// A line with nothing to show keeps the last one.
    pub fn offer(&mut self, raw: &str, now: Instant) -> Option<String> {
        let line = clean(raw)?;
        if self.shown.as_ref() == Some(&line) {
            self.pending = None;
            return None;
        }
        self.pending = Some(line);
        self.flush(now)
    }

    /// When the line held back may go out.
    pub fn due(&self) -> Option<Instant> {
        self.pending.as_ref()?;
        self.sent_at.map(|t| t + self.every)
    }

    /// The held-back line, once it is due.
    pub fn flush(&mut self, now: Instant) -> Option<String> {
        if self.sent_at.is_some_and(|t| now < t + self.every) {
            return None;
        }
        let line = self.pending.take()?;
        self.shown = Some(line.clone());
        self.sent_at = Some(now);
        Some(line)
    }
}
