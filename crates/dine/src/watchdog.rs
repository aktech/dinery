//! The watchdog's judgements, apart from the daemon so they can be tested
//! on their own: whether an agent is alive, gone or stalled from what
//! `dine-guest health` and its screen report, which OOM kills are new, how much memory an
//! auto-grow gives, and what an agent is told when dine starts it again.

use dine_proto::health::{GuestHealth, OomKill, SessionHealth};
use std::time::Duration;

/// A tool that uses at least this share of one CPU between two looks
/// makes progress.
pub const TOOL_CPU_SHARE: f64 = 0.01;
/// The stall window when the machine sets none.
pub const STALL_DEFAULT: Duration = Duration::from_secs(3 * 60);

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

/// Judges one session. `working`: dine shows the agent working.
/// `quiet_ms`: how long it has made no progress (`Progress::observe`).
pub fn judge(working: bool, h: &SessionHealth, quiet_ms: u64, stall: Duration) -> Verdict {
    if !h.server {
        return Verdict::Gone;
    }
    if let Some(code) = h.exit {
        return Verdict::Exited(code);
    }
    if working && quiet_ms >= stall.as_millis() as u64 {
        return Verdict::Stalled { quiet_ms };
    }
    Verdict::Alive
}

/// Whether a working agent gets anywhere, from the looks the watchdog
/// takes at it. Progress is its screen changing in a way that means
/// something (not its spinner glyph or elapsed time, but a token counter
/// or a new tool line), or the tool it runs using CPU or writing.
#[derive(Debug, Default, Clone)]
pub struct Progress {
    /// When it last made progress, in Unix ms.
    at_ms: Option<u64>,
    screen: Option<String>,
    tool: Option<Tool>,
}

/// What the agent's tool did so far, as one look saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tool {
    procs: Vec<String>,
    cpu_ms: u64,
    io: u64,
}

impl Tool {
    /// The tool's processes and their use, or, from an older dine-guest
    /// that does not tell them apart, the whole session's CPU.
    fn of(h: &SessionHealth) -> Option<Tool> {
        Some(Tool {
            procs: h.busy.clone().unwrap_or_default(),
            cpu_ms: h.busy_cpu_ms.or(h.cpu_ms)?,
            io: h.busy_io.unwrap_or(0),
        })
    }
}

impl Progress {
    /// One look at `now_ms`: its screen (`None`: it could not be read) and
    /// its session's health. Returns how long it has made no progress.
    pub fn observe(&mut self, now_ms: u64, screen: Option<&str>, h: &SessionHealth) -> u64 {
        let screen = screen.map(meaningful);
        let tool = Tool::of(h);
        let last = self.at_ms.unwrap_or(now_ms);
        let moved = match (&self.tool, &tool) {
            (Some(a), Some(b)) if a.procs == b.procs => {
                let share = now_ms.saturating_sub(last).max(1) as f64 * TOOL_CPU_SHARE;
                b.io > a.io || b.cpu_ms.saturating_sub(a.cpu_ms) as f64 >= share
            }
            // Another tool started or ended.
            (Some(_), Some(_)) => true,
            _ => false,
        };
        // A screen that cannot be read is no grounds for a stall.
        let progress = self.at_ms.is_none() || screen.is_none() || screen != self.screen || moved;
        self.screen = screen;
        if progress {
            self.at_ms = Some(now_ms);
            self.tool = tool;
        } else if self.tool.is_none() {
            self.tool = tool;
        }
        now_ms.saturating_sub(self.at_ms.unwrap_or(now_ms))
    }
}

/// Why an agent is stalled, for people: "no progress for 12 minutes; tool
/// `sleep 600` running".
pub fn stall_reason(quiet_ms: u64, h: &SessionHealth) -> String {
    // The newest process of the tool: the command itself, not its shell.
    let tool = h
        .busy
        .as_ref()
        .and_then(|b| b.last())
        .map(|p| p.split_once(' ').map_or(p.as_str(), |(_, cmd)| cmd))
        .map(|cmd| crate::model::clip(cmd.trim(), 60));
    let running = match (&h.busy, tool) {
        (_, Some(cmd)) => format!("; tool `{cmd}` running"),
        (Some(_), None) => "; no tool running".into(),
        // An older dine-guest does not say.
        (None, None) => String::new(),
    };
    format!("no progress for {}{running}", span(quiet_ms / 1000))
}

/// A screen without what changes on its own while nothing happens: spinner
/// glyphs and elapsed times ("1h 19m", "79s", "0:42").
fn meaningful(screen: &str) -> String {
    screen
        .lines()
        .map(|line| {
            line.split_whitespace()
                .map(|w| w.trim_matches(|c: char| SPINNERS.contains(&c) || frame(c)))
                .filter(|w| !w.is_empty() && !elapsed(w))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Glyphs that spin or blink in front of a working agent's status line
/// (Claude Code's, Codex's bullet, the direction of its token counter).
const SPINNERS: &[char] = &['·', '✢', '✳', '✶', '✻', '✽', '*', '•', '◦', '↑', '↓'];

/// Braille spinners.
fn frame(c: char) -> bool {
    matches!(c, '\u{2800}'..='\u{28ff}')
}

/// `79s`, `19m`, `1h`, `250ms`, `0:42`, `(12s`: an elapsed time.
fn elapsed(word: &str) -> bool {
    let w = word.trim_matches(|c: char| "()[],;".contains(c));
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.');
    if let Some((m, s)) = w.split_once(':') {
        return digits(m) && s.split(':').all(|p| p.len() == 2 && digits(p));
    }
    ["ms", "s", "m", "h", "d"]
        .iter()
        .any(|u| w.strip_suffix(u).is_some_and(digits))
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
