//! The watchdog's judgements: alive, gone, exited or stalled; new OOM
//! kills; auto-grow sizes; and what an agent started again is told.

use dine::watchdog::{Cause, OomSeen, Progress, Verdict, grow, judge, new_kills, stall_reason};
use dine_proto::health::{GuestHealth, OomKill, SessionHealth};
use std::time::Duration;

const STALL: Duration = Duration::from_secs(600);
const MIN: u64 = 60_000;

fn live(quiet_ms: u64) -> SessionHealth {
    SessionHealth {
        server: true,
        pid: Some(40),
        exit: None,
        quiet_ms: Some(quiet_ms),
        cpu_ms: Some(0),
        guest: None,
        busy: None,
        busy_cpu_ms: None,
        busy_io: None,
    }
}

#[test]
fn a_session_whose_server_is_gone_is_gone_whatever_it_said_before() {
    assert_eq!(
        judge(true, &SessionHealth::default(), 0, STALL),
        Verdict::Gone
    );
    assert_eq!(
        judge(false, &SessionHealth::default(), 0, STALL),
        Verdict::Gone
    );
}

#[test]
fn an_exit_the_monitor_missed_is_an_exit() {
    let h = SessionHealth {
        exit: Some(137),
        pid: None,
        ..live(0)
    };
    assert_eq!(judge(true, &h, 0, STALL), Verdict::Exited(137));
}

#[test]
fn working_without_progress_for_the_whole_window_is_stalled() {
    assert_eq!(
        judge(true, &live(0), 11 * MIN, STALL),
        Verdict::Stalled { quiet_ms: 11 * MIN }
    );
}

#[test]
fn progress_or_not_working_is_alive() {
    assert_eq!(judge(true, &live(0), MIN, STALL), Verdict::Alive);
    // Waiting for someone is not a stall.
    assert_eq!(judge(false, &live(0), 20 * MIN, STALL), Verdict::Alive);
}

fn kills(boot: &str, seqs: &[u64]) -> GuestHealth {
    GuestHealth {
        boot: boot.into(),
        oom_kills: seqs
            .iter()
            .map(|s| OomKill {
                seq: *s,
                pid: *s as i32,
                name: "rustc".into(),
            })
            .collect(),
        sessions: Default::default(),
        guest: None,
    }
}

#[test]
fn each_oom_kill_is_new_once_and_a_new_boot_counts_again() {
    let mut seen = OomSeen::default();
    assert_eq!(new_kills(&mut seen, &kills("b1", &[5, 9])).len(), 2);
    assert!(new_kills(&mut seen, &kills("b1", &[5, 9])).is_empty());
    let next = new_kills(&mut seen, &kills("b1", &[5, 9, 12]));
    assert_eq!(next.iter().map(|k| k.seq).collect::<Vec<_>>(), [12]);
    assert_eq!(new_kills(&mut seen, &kills("b2", &[3])).len(), 1);
    // A guest that cannot read its kernel log says nothing new.
    assert!(new_kills(&mut seen, &kills("", &[])).is_empty());
}

#[test]
fn auto_grow_doubles_in_128_mb_steps_up_to_the_ceiling() {
    assert_eq!(grow(2048, 8192), Some(4096));
    assert_eq!(grow(4096, 8192), Some(8192));
    assert_eq!(grow(6144, 8192), Some(8192));
    assert_eq!(grow(8192, 8192), None);
    assert_eq!(grow(4096, 4100), None);
    assert_eq!(grow(700, 8192), Some(1408));
}

#[test]
fn an_agent_killed_for_memory_is_told_so_and_what_it_has_now() {
    let c = Cause::Exit {
        code: 137,
        oom: Some("cargo".into()),
    };
    let t = c.told(Some((8192, Some(4096))));
    assert!(
        t.contains("killed for running out of memory (exit code 137"),
        "{t}"
    );
    assert!(t.contains("from 4 GB to 8 GB"), "{t}");
    assert!(t.contains("Continue where you left off"), "{t}");
    let t = c.told(Some((4096, None)));
    assert!(t.contains("The sandbox has 4 GB of memory"), "{t}");
}

#[test]
fn a_vanished_or_crashed_agent_is_told_what_dine_saw() {
    let t = Cause::Gone { oom: None }.told(None);
    assert!(
        t.contains("terminal session ended without reporting an exit"),
        "{t}"
    );
    let t = Cause::Exit { code: 1, oom: None }.told(None);
    assert!(t.contains("exited unexpectedly (exit code 1)"), "{t}");
    assert!(!t.contains("memory"), "{t}");
}

// Progress: what dine counts as an agent getting somewhere while it says
// it works. Each test drives a fake terminal and a fake tool on a clock it
// controls, looking every 15 s as the watchdog does.

const STALL3: Duration = Duration::from_secs(180);
const LOOK: u64 = 15_000;

/// Claude Code's screen while a tool runs: spinner glyph `g`, elapsed time
/// `t`, token counter `k`.
fn claude_screen(g: char, t: &str, k: &str) -> String {
    format!(
        "⏺ Bash(python3 - <<'EOF' import time ...)\n  ⎿  Running…\n\n{g} Enchanting… ({t} · ↓ {k} tokens · esc to interrupt)\n\n────────────\n> \n────────────\n  ⏵⏵ auto mode on (shift+tab to cycle)\n"
    )
}

/// The elapsed time Claude Code shows `ms` into a turn: `59s`, `1h 19m`.
fn elapsed(ms: u64) -> String {
    let s = ms / 1000 + 79 * 60;
    match s {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m {}s", s / 60, s % 60),
        s => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

/// A session whose program runs, with tool `busy` using `cpu_ms` of CPU and
/// having written `io` bytes so far.
fn tool(busy: &[&str], cpu_ms: u64, io: u64) -> SessionHealth {
    SessionHealth {
        busy: Some(busy.iter().map(|s| s.to_string()).collect()),
        busy_cpu_ms: Some(cpu_ms),
        busy_io: Some(io),
        ..live(0)
    }
}

/// Looks every 15 s for `mins` minutes; `at` gives the screen and the
/// session at each look. Returns how long the agent had made no progress
/// at the last look.
fn run(mins: u64, at: impl Fn(u64, usize) -> (String, SessionHealth)) -> (u64, SessionHealth) {
    let mut p = Progress::default();
    let (mut quiet, mut last) = (0, SessionHealth::default());
    for (n, now) in (0..=mins * MIN).step_by(LOOK as usize).enumerate() {
        let (screen, h) = at(now, n);
        quiet = p.observe(now, Some(&screen), &h);
        last = h;
    }
    (quiet, last)
}

const GLYPHS: [char; 6] = ['·', '✢', '✳', '✶', '✻', '✽'];

#[test]
fn a_spinner_and_timer_that_tick_while_the_counter_is_frozen_is_a_stall() {
    let hang = tool(&["812 /bin/bash -c sleep 600", "813 sleep 600"], 30, 0);
    let (quiet, h) = run(4, |now, n| {
        let s = claude_screen(GLYPHS[n % GLYPHS.len()], &elapsed(now), "100.4k");
        (s, hang.clone())
    });
    assert!(quiet >= 3 * MIN, "quiet only {quiet} ms");
    assert_eq!(
        judge(true, &h, quiet, STALL3),
        Verdict::Stalled { quiet_ms: quiet }
    );
    assert_eq!(
        stall_reason(12 * MIN, &h),
        "no progress for 12 minutes; tool `sleep 600` running"
    );
    // Before the window is up it is still working.
    let (quiet, h) = run(2, |now, n| {
        let s = claude_screen(GLYPHS[n % GLYPHS.len()], &elapsed(now), "100.4k");
        (s, hang.clone())
    });
    assert_eq!(judge(true, &h, quiet, STALL3), Verdict::Alive);
}

#[test]
fn a_token_counter_that_moves_is_progress() {
    let (quiet, h) = run(10, |now, n| {
        let k = format!("{:.1}k", 100.0 + n as f64 / 10.0);
        let s = claude_screen(GLYPHS[n % GLYPHS.len()], &elapsed(now), &k);
        (s, live(0))
    });
    assert!(quiet < MIN, "quiet {quiet} ms");
    assert_eq!(judge(true, &h, quiet, STALL3), Verdict::Alive);
}

#[test]
fn a_new_tool_line_is_progress() {
    let (quiet, _) = run(10, |now, n| {
        let mut s = claude_screen('✻', &elapsed(now), "100.4k");
        // A new line every 2 minutes.
        for i in 0..=n / 8 {
            s.push_str(&format!("⏺ Read(src/file{i}.rs)\n"));
        }
        (s, live(0))
    });
    assert!(quiet < 3 * MIN, "quiet {quiet} ms");
}

#[test]
fn a_busy_tool_using_the_cpu_is_progress() {
    let (quiet, h) = run(10, |now, n| {
        let s = claude_screen(GLYPHS[n % GLYPHS.len()], &elapsed(now), "100.4k");
        // A compile: 90% of a core.
        (s, tool(&["900 cargo build"], now * 9 / 10, 0))
    });
    assert!(quiet < MIN, "quiet {quiet} ms");
    assert_eq!(judge(true, &h, quiet, STALL3), Verdict::Alive);
}

#[test]
fn a_tool_writing_output_is_progress() {
    let (quiet, _) = run(10, |now, _| {
        let s = claude_screen('✻', &elapsed(now), "100.4k");
        (s, tool(&["900 curl -o big.tar"], 0, now * 100))
    });
    assert!(quiet < MIN, "quiet {quiet} ms");
}

#[test]
fn a_codex_timer_alone_is_no_progress() {
    let (quiet, _) = run(4, |now, _| {
        let s = format!("• Working ({}s • esc to interrupt)\n› ", now / 1000);
        (s, live(0))
    });
    assert!(quiet >= 3 * MIN, "quiet only {quiet} ms");
}

#[test]
fn a_screen_dine_could_not_read_is_no_stall() {
    let mut p = Progress::default();
    let h = live(0);
    for now in (0..=10 * MIN).step_by(LOOK as usize) {
        assert_eq!(p.observe(now, None, &h), 0);
    }
}

#[test]
fn a_stall_without_a_tool_says_so() {
    assert_eq!(
        stall_reason(4 * MIN, &tool(&[], 0, 0)),
        "no progress for 4 minutes; no tool running"
    );
}
