//! The watchdog's judgements: alive, gone, exited or stalled; new OOM
//! kills; auto-grow sizes; and what an agent started again is told.

use dine::watchdog::{Cause, CpuHistory, OomSeen, Verdict, grow, judge, new_kills};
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
    }
}

#[test]
fn a_session_whose_server_is_gone_is_gone_whatever_it_said_before() {
    assert_eq!(
        judge(true, &SessionHealth::default(), Some(0), STALL),
        Verdict::Gone
    );
    assert_eq!(
        judge(false, &SessionHealth::default(), None, STALL),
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
    assert_eq!(judge(true, &h, None, STALL), Verdict::Exited(137));
}

#[test]
fn working_quiet_and_idle_for_the_whole_window_is_stalled() {
    assert_eq!(
        judge(true, &live(11 * MIN), Some(100), STALL),
        Verdict::Stalled { quiet_ms: 11 * MIN }
    );
}

#[test]
fn output_cpu_or_not_working_is_alive() {
    // Printed recently: a spinner, a build log.
    assert_eq!(judge(true, &live(MIN), Some(0), STALL), Verdict::Alive);
    // Silent, but a compile is using the CPU.
    assert_eq!(
        judge(true, &live(20 * MIN), Some(5 * MIN), STALL),
        Verdict::Alive
    );
    // Waiting for someone is not a stall.
    assert_eq!(
        judge(false, &live(20 * MIN), Some(0), STALL),
        Verdict::Alive
    );
    // Not watched for a whole window yet: no grounds.
    assert_eq!(judge(true, &live(20 * MIN), None, STALL), Verdict::Alive);
}

#[test]
fn cpu_history_answers_once_it_covers_the_window_and_restarts_with_a_new_program() {
    let mut h = CpuHistory::default();
    assert_eq!(h.observe(0, 7, 1000, STALL), None);
    assert_eq!(h.observe(5 * MIN, 7, 1500, STALL), None);
    assert_eq!(h.observe(10 * MIN, 7, 1600, STALL), Some(600));
    assert_eq!(h.observe(15 * MIN, 7, 9000, STALL), Some(7500));
    assert_eq!(h.observe(20 * MIN, 7, 9000, STALL), Some(7400));
    // Started again: its CPU counts from zero, and from now.
    assert_eq!(h.observe(21 * MIN, 8, 10, STALL), None);
    assert_eq!(h.observe(31 * MIN, 8, 20, STALL), Some(10));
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
fn a_stalled_or_vanished_agent_is_told_what_dine_saw() {
    let t = Cause::Stalled { secs: 600 }.told(None);
    assert!(t.contains("no progress for 10 minutes"), "{t}");
    let t = Cause::Gone { oom: None }.told(None);
    assert!(
        t.contains("terminal session ended without reporting an exit"),
        "{t}"
    );
    let t = Cause::Exit { code: 1, oom: None }.told(None);
    assert!(t.contains("exited unexpectedly (exit code 1)"), "{t}");
    assert!(!t.contains("memory"), "{t}");
}
