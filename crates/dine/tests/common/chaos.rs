//! The chaos suite's report: each scenario names the fault it injects and
//! the invariants it checks, and on its end (passed, failed or skipped)
//! appends one JSON line to `$DINE_CHAOS_REPORT`, which
//! `scripts/chaos/report.sh` turns into a table. Without the variable it
//! only prints the line to stderr.

use std::io::Write;
use std::time::Instant;

/// What a user must be able to count on, whatever fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invariant {
    /// The agent's files are as it left them.
    FilesIntact,
    /// The agent's conversation is as it left it.
    ConversationIntact,
    /// A running agent is never restarted or interrupted by the fault.
    KeepsRunning,
    /// An agent the fault stopped is started again on its own
    /// conversation and told to carry on, without anyone's help.
    Resumes,
    /// What dined reports (sandbox state, agent status, its message)
    /// matches what is true in the sandbox, and never says nothing.
    StatusTruthful,
    /// The sandbox's secret rules let every placeholder pass, so no model
    /// request is ever refused with 403.
    No403,
}

impl Invariant {
    pub fn name(self) -> &'static str {
        match self {
            Invariant::FilesIntact => "files intact",
            Invariant::ConversationIntact => "conversation intact",
            Invariant::KeepsRunning => "agents keep running",
            Invariant::Resumes => "agent resumes",
            Invariant::StatusTruthful => "status truthful",
            Invariant::No403 => "no 403",
        }
    }
}

pub struct Scenario {
    name: &'static str,
    fault: &'static str,
    started: Instant,
    checked: Vec<Invariant>,
    checking: Option<Invariant>,
    skipped: Option<String>,
}

impl Scenario {
    pub fn new(name: &'static str, fault: &'static str) -> Scenario {
        eprintln!("chaos: {name}: {fault}");
        Scenario {
            name,
            fault,
            started: Instant::now(),
            checked: Vec::new(),
            checking: None,
            skipped: None,
        }
    }

    /// Marks `inv` as being checked: a panic until the next call is
    /// reported as that invariant broken.
    pub fn checking(&mut self, inv: Invariant) {
        if let Some(done) = self.checking.replace(inv)
            && !self.checked.contains(&done)
        {
            self.checked.push(done);
        }
    }

    /// The scenario cannot run here, and says why.
    pub fn skip(&mut self, why: impl Into<String>) {
        self.skipped = Some(why.into());
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        let broken = std::thread::panicking().then(|| self.checking.take());
        if let Some(done) = self.checking.take()
            && !self.checked.contains(&done)
        {
            self.checked.push(done);
        }
        let (result, detail) = match (&self.skipped, broken) {
            (Some(why), None) => ("skip", why.clone()),
            (_, Some(Some(inv))) => ("fail", format!("broken: {}", inv.name())),
            (_, Some(None)) => ("fail", "failed before any invariant was checked".into()),
            (None, None) => ("pass", String::new()),
        };
        let line = serde_json::json!({
            "scenario": self.name,
            "fault": self.fault,
            "invariants": self.checked.iter().map(|i| i.name()).collect::<Vec<_>>(),
            "result": result,
            "detail": detail,
            "secs": (self.started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        })
        .to_string();
        eprintln!("chaos report: {line}");
        if let Some(path) = std::env::var_os("DINE_CHAOS_REPORT")
            && let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}
