use dine_guest::status::StatusTracker;
use dine_proto::AgentStatus::*;
use std::time::{Duration, Instant};

#[test]
fn activity_drives_status_until_a_hook_speaks() {
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    assert_eq!(s.current(t0), Starting);
    s.on_output(t0);
    assert_eq!(s.current(t0 + Duration::from_secs(1)), Working);
    assert_eq!(s.current(t0 + Duration::from_secs(4)), Idle);

    s.on_hook(NeedsInput);
    s.on_output(t0 + Duration::from_secs(5));
    assert_eq!(
        s.current(t0 + Duration::from_secs(5)),
        NeedsInput,
        "hooks win over output once seen"
    );
    s.on_hook(Working);
    assert_eq!(s.current(t0 + Duration::from_secs(60)), Working);
}

#[test]
fn exit_is_final() {
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    s.on_exit(2);
    s.on_hook(Working);
    s.on_output(t0);
    assert_eq!(s.current(t0), Exited { code: 2 });
}

mod activity {
    use dine_guest::status::{Activity, QUIET};
    use dine_proto::AgentStatus::*;
    use std::time::{Duration, Instant};

    #[test]
    fn says_nothing_before_any_output() {
        assert_eq!(Activity::default().status(Instant::now()), None);
    }

    #[test]
    fn output_is_working_until_the_terminal_is_quiet_then_idle() {
        let t0 = Instant::now();
        let mut a = Activity::default();
        a.on_output(t0);
        assert_eq!(a.status(t0), Some(Working));
        assert_eq!(
            a.status(t0 + QUIET - Duration::from_millis(1)),
            Some(Working)
        );
        assert_eq!(a.status(t0 + QUIET), Some(Idle));
        a.on_output(t0 + QUIET * 2);
        assert_eq!(
            a.status(t0 + QUIET * 2),
            Some(Working),
            "output again wakes it"
        );
    }

    #[test]
    fn never_guesses_that_the_agent_needs_input() {
        let t0 = Instant::now();
        let mut a = Activity::default();
        for i in 0..100u32 {
            let t = t0 + Duration::from_millis(37) * i;
            a.on_output(t);
            for later in [0, 1, 5, 60, 3600] {
                let s = a.status(t + Duration::from_secs(later));
                assert!(matches!(s, Some(Working | Idle)), "{s:?}");
            }
        }
    }
}

#[test]
fn a_hook_cannot_claim_the_agent_exited() {
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    s.on_output(t0);
    s.on_hook(Exited { code: 0 });
    assert_eq!(s.current(t0), Working);
}

/// An agent with no working hook (Codex) says only how its turn ended.
/// Waiting for the person holds through the turn's own closing output and
/// ends with output that comes later: the person typing, a new turn.
#[test]
fn a_turn_that_ends_waiting_holds_needs_input_until_output_resumes() {
    use dine_guest::status::QUIET;
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    s.on_output(t0);
    s.on_turn_end(NeedsInput, t0 + Duration::from_secs(1));
    s.on_output(t0 + Duration::from_secs(2));
    assert_eq!(s.current(t0 + Duration::from_secs(2)), NeedsInput);
    assert_eq!(s.current(t0 + Duration::from_secs(600)), NeedsInput);
    let typed = t0 + Duration::from_secs(1) + QUIET + Duration::from_secs(60);
    s.on_output(typed);
    assert_eq!(s.current(typed), Working);
    assert_eq!(s.current(typed + QUIET), Idle);

    // A turn that ends done changes nothing: the quiet terminal says idle.
    s.on_turn_end(Idle, typed + QUIET);
    assert_eq!(s.current(typed + QUIET), Idle);
    s.on_output(typed + QUIET * 2);
    assert_eq!(s.current(typed + QUIET * 2), Working);
}

/// With hooks reporting, how a turn ended is one more hook report.
#[test]
fn a_turn_end_is_a_hook_report_for_an_agent_with_hooks() {
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    s.on_hook(Working);
    s.on_turn_end(NeedsInput, t0);
    assert_eq!(s.current(t0), NeedsInput);
    s.on_turn_end(Idle, t0);
    assert_eq!(s.current(t0), Idle);
}

/// A turn that ended asking the person (its last message) is told apart
/// from a prompt the agent is blocked on: its input box is free.
#[test]
fn a_turn_that_ended_asking_is_told_apart_from_a_prompt() {
    let t0 = Instant::now();
    let mut s = StatusTracker::default();
    s.on_hook(Working);
    assert!(!s.asked(t0));
    s.on_turn_end(NeedsInput, t0);
    assert_eq!(s.current(t0), NeedsInput);
    assert!(s.asked(t0));
    // A new turn, then a permission prompt in it: a prompt.
    s.on_hook(Working);
    assert!(!s.asked(t0));
    s.on_hook(NeedsInput);
    assert_eq!(s.current(t0), NeedsInput);
    assert!(!s.asked(t0));
    // A turn that ends done is no question.
    s.on_turn_end(Idle, t0);
    assert!(!s.asked(t0));

    // One whose output alone says it works (Codex): its turn's end too.
    let mut c = StatusTracker::default();
    c.on_output(t0);
    c.on_turn_end(NeedsInput, t0 + Duration::from_secs(1));
    assert!(c.asked(t0 + Duration::from_secs(60)));
}
