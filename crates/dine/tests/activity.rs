//! dined passes an agent's activity line on to phones at most every two
//! seconds, and only when it changed, whatever the guest sends.

use dine::daemon::activity::Feed;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(2);

#[test]
fn the_first_line_goes_out_at_once_and_a_repeat_never_does() {
    let t = Instant::now();
    let mut f = Feed::new(EVERY);
    assert_eq!(
        f.offer("Compiling worker", t).as_deref(),
        Some("Compiling worker")
    );
    assert_eq!(f.offer("Compiling worker", t + EVERY * 3), None);
    assert_eq!(f.due(), None);
}

#[test]
fn a_chatty_terminal_gets_its_newest_line_out_once_per_interval() {
    let t = Instant::now();
    let mut f = Feed::new(EVERY);
    f.offer("line 0", t);
    for i in 1..50 {
        let at = t + Duration::from_millis(20 * i);
        assert_eq!(f.offer(&format!("line {i}"), at), None, "held back");
    }
    assert_eq!(f.due(), Some(t + EVERY));
    assert_eq!(f.flush(t + EVERY - Duration::from_millis(1)), None);
    assert_eq!(f.flush(t + EVERY).as_deref(), Some("line 49"));
    assert_eq!(f.due(), None);
    // The next change waits for the next interval again.
    assert_eq!(f.offer("line 50", t + EVERY + Duration::from_secs(1)), None);
    assert_eq!(f.due(), Some(t + EVERY * 2));
}

#[test]
fn a_change_that_reverts_before_it_is_due_is_never_sent() {
    let t = Instant::now();
    let mut f = Feed::new(EVERY);
    f.offer("idle", t);
    f.offer("working", t + Duration::from_millis(500));
    f.offer("idle", t + Duration::from_secs(1));
    assert_eq!(f.due(), None);
    assert_eq!(f.flush(t + EVERY), None);
}

#[test]
fn the_guests_line_is_cleaned_and_blank_lines_keep_the_last_one() {
    let t = Instant::now();
    let mut f = Feed::new(EVERY);
    let sent = f
        .offer(&format!("ok\x1b\x07\u{9b} {}", "x".repeat(500)), t)
        .unwrap();
    assert!(sent.starts_with("ok x") && !sent.chars().any(char::is_control));
    assert_eq!(sent.chars().count(), dine_proto::activity::MAX_CHARS);
    assert_eq!(f.offer("", t + EVERY * 2), None);
    assert_eq!(f.offer("╭────╮", t + EVERY * 3), None);
    assert_eq!(f.due(), None);
}
