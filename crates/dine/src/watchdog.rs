//! The watchdog's judgements, apart from the daemon so they can be tested
//! on their own: whether an agent is alive, gone or stalled from what
//! `dine-guest health` reports, which OOM kills are new, how much memory an
//! auto-grow gives, and what an agent is told when dine starts it again.

use dine_proto::health::{GuestHealth, OomKill, SessionHealth};
use std::collections::VecDeque;
use std::time::Duration;

/// An agent that reports working but has printed nothing, had no hook
/// event and used less than this share of one CPU for the whole stall
/// window is stalled.
pub const STALL_CPU_SHARE: f64 = 0.01;
/// The stall window when the machine sets none.
pub const STALL_DEFAULT: Duration = Duration::from_secs(10 * 60);

/// What the watchdog makes of one session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Alive,
    /// No server answers: whatever ran is gone and never reported an exit.
    Gone,
    /// The program exited with this code.
    Exited(i32),
    /// Working, with no output, no hook and almost no CPU for this long.
    Stalled {
        quiet_ms: u64,
    },
}

/// The CPU samples of one agent's session, kept long enough to cover one
/// stall window.
#[derive(Debug, Default, Clone)]
pub struct CpuHistory {
    /// (when, in Unix ms; the program's pid; its session's CPU ms then)
    samples: VecDeque<(u64, i32, u64)>,
}

impl CpuHistory {
    /// Adds a sample and returns the CPU the session used over the last
    /// `window`, or `None` until the history covers that long for the
    /// same program.
    pub fn observe(&mut self, now_ms: u64, pid: i32, cpu_ms: u64, window: Duration) -> Option<u64> {
        // Another program in the same id: its history starts again.
        if self.samples.back().is_some_and(|(_, p, _)| *p != pid) {
            self.samples.clear();
        }
        self.samples.push_back((now_ms, pid, cpu_ms));
        let since = now_ms.checked_sub(window.as_millis() as u64)?;
        // Keep the newest sample at or before the window's start.
        while self.samples.len() > 2 && self.samples[1].0 <= since {
            self.samples.pop_front();
        }
        let (t0, _, c0) = *self.samples.front()?;
        (t0 <= since).then(|| cpu_ms.saturating_sub(c0))
    }
}

/// Judges one session. `working`: dine shows the agent working.
/// `cpu_used`: what `CpuHistory::observe` returned for it.
pub fn judge(working: bool, h: &SessionHealth, cpu_used: Option<u64>, stall: Duration) -> Verdict {
    if !h.server {
        return Verdict::Gone;
    }
    if let Some(code) = h.exit {
        return Verdict::Exited(code);
    }
    let window = stall.as_millis() as u64;
    let quiet = h.quiet_ms.unwrap_or(0);
    let idle_cpu = cpu_used.is_some_and(|c| (c as f64) < window as f64 * STALL_CPU_SHARE);
    if working && quiet >= window && idle_cpu {
        return Verdict::Stalled { quiet_ms: quiet };
    }
    Verdict::Alive
}

/// The last OOM kill dined has accounted for in a sandbox.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OomSeen {
    pub boot: String,
    pub seq: u64,
}

/// The kills in `h` that `seen` has not accounted for, and moves `seen`
/// past them. A new boot starts the count again.
pub fn new_kills(seen: &mut OomSeen, h: &GuestHealth) -> Vec<OomKill> {
    if h.boot.is_empty() {
        return Vec::new();
    }
    if seen.boot != h.boot {
        *seen = OomSeen {
            boot: h.boot.clone(),
            seq: 0,
        };
    }
    let fresh: Vec<OomKill> = h
        .oom_kills
        .iter()
        .filter(|k| k.seq > seen.seq)
        .cloned()
        .collect();
    if let Some(last) = fresh.last() {
        seen.seq = last.seq;
    }
    fresh
}

/// The memory an auto-grow gives a sandbox of `current_mib` with a
/// ceiling of `max_mib`: double, in 128 MB steps, never past the ceiling.
/// `None` when it is at the ceiling already.
pub fn grow(current_mib: u32, max_mib: u32) -> Option<u32> {
    let max = max_mib / 128 * 128;
    if current_mib >= max {
        return None;
    }
    let doubled = current_mib.saturating_mul(2).div_ceil(128) * 128;
    Some(doubled.clamp(current_mib + 128, max))
}

/// Why dine starts an agent's program again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// It exited with `code`; `oom` names what the kernel killed for want
    /// of memory just before, if anything.
    Exit { code: i32, oom: Option<String> },
    /// Its terminal session vanished without reporting an exit.
    Gone { oom: Option<String> },
    /// It made no progress for this many seconds, so dine stopped it.
    Stalled { secs: u64 },
}

impl Cause {
    /// What happened, in a phrase that fits "Your agent program ...".
    fn what(&self) -> String {
        match self {
            Cause::Exit { code, oom: Some(p) } => format!(
                "was killed for running out of memory (exit code {code}; the kernel killed `{p}`)"
            ),
            Cause::Exit { code, oom: None } => {
                format!(
                    "exited unexpectedly (exit code {code}{})",
                    killed_hint(*code)
                )
            }
            Cause::Gone { oom: Some(p) } => format!(
                "stopped when the kernel killed `{p}` for running out of memory, and its terminal session ended without an exit code"
            ),
            Cause::Gone { oom: None } => {
                "stopped: its terminal session ended without reporting an exit".into()
            }
            Cause::Stalled { secs } => format!(
                "made no progress for {} (no output, no hook events, almost no CPU), so dine stopped it",
                span(*secs)
            ),
        }
    }

    pub fn oom(&self) -> bool {
        matches!(
            self,
            Cause::Exit { oom: Some(_), .. } | Cause::Gone { oom: Some(_) }
        )
    }

    /// What the agent is told once its program runs again. `memory` is
    /// the sandbox's memory now, and what it was before an auto-grow.
    pub fn told(&self, memory: Option<(u32, Option<u32>)>) -> String {
        let mut s = format!(
            "Your agent program {} and dine started it again on this conversation.",
            self.what()
        );
        if self.oom() {
            match memory {
                Some((now, Some(before))) => s.push_str(&format!(
                    " dine grew the sandbox's memory from {} to {}.",
                    gb(before),
                    gb(now)
                )),
                Some((now, None)) => {
                    s.push_str(&format!(" The sandbox has {} of memory.", gb(now)))
                }
                None => {}
            }
            s.push_str(" Use less memory from here, for example fewer parallel build jobs (CARGO_BUILD_JOBS=1, make -j1).");
        }
        if matches!(self, Cause::Stalled { .. }) {
            s.push_str(" If a command was hanging, do not run it the same way again.");
        }
        s.push_str(" Your files are intact. Continue where you left off; if you had already finished, say so and wait.");
        s
    }

    /// The reason in a few words, for the note once dine gives up.
    pub fn short(&self) -> String {
        match self {
            Cause::Exit { code, oom: Some(_) } => {
                format!("killed for running out of memory, exit code {code}")
            }
            Cause::Exit {
                code: 137,
                oom: None,
            } => "exit code 137: killed, often for want of memory".into(),
            Cause::Exit { code, oom: None } => format!("exit code {code}"),
            Cause::Gone { oom: Some(_) } => "killed for running out of memory".into(),
            Cause::Gone { oom: None } => "its terminal session vanished".into(),
            Cause::Stalled { secs } => format!("no progress for {}", span(*secs)),
        }
    }
}

/// Says what an exit code usually means, when nothing says more.
pub fn killed_hint(code: i32) -> &'static str {
    match code {
        137 => ", which usually means it was killed, often for running out of memory",
        139 => ", a crash",
        _ => "",
    }
}

/// `10 minutes`, `90 seconds`.
pub fn span(secs: u64) -> String {
    match secs {
        s if s < 120 => format!("{s} seconds"),
        s if s < 2 * 3600 => format!("{} minutes", s / 60),
        s => format!("{} hours", s / 3600),
    }
}

/// `4 GB`, `1.5 GB`.
pub fn gb(mib: u32) -> String {
    let g = f64::from(mib) / 1024.0;
    if (g - g.round()).abs() < 0.05 {
        format!("{} GB", g.round())
    } else {
        format!("{g:.1} GB")
    }
}
