//! The watches that produce machine notices: low memory, machines that
//! go offline and come back, and connection tokens near their end date.

use dine::notify::watch::{
    Change, Expiries, Expiry, Presence, Pressure, memory_used_pct, reporter,
};
use dine::usage::Group;

const MIN: u64 = 60_000;
const DAY: u64 = 86_400;

/// The notices due at `now` (Unix seconds) for tokens expiring at `ends`.
fn due(e: &mut Expiries, tokens: &[(&str, u64)], now: u64) -> Vec<(String, Expiry)> {
    let tokens: Vec<(String, u64)> = tokens.iter().map(|(n, t)| (n.to_string(), *t)).collect();
    e.due(&tokens, now)
        .into_iter()
        .map(|(n, _, kind)| (n, kind))
        .collect()
}

#[test]
fn a_token_is_told_of_once_a_week_before_it_expires_and_once_when_it_has() {
    let ends = 100 * DAY;
    let mut e = Expiries::default();
    let t = [("cf", ends)];
    assert!(due(&mut e, &t, ends - 8 * DAY).is_empty(), "not yet");
    assert_eq!(
        due(&mut e, &t, ends - 7 * DAY),
        [("cf".to_string(), Expiry::Soon)]
    );
    assert!(due(&mut e, &t, ends - 6 * DAY).is_empty(), "told already");
    assert!(due(&mut e, &t, ends - 1).is_empty());
    assert_eq!(due(&mut e, &t, ends), [("cf".to_string(), Expiry::Expired)]);
    assert!(due(&mut e, &t, ends + 30 * DAY).is_empty(), "told already");
}

#[test]
fn a_token_connected_again_with_a_new_end_date_is_told_of_again() {
    let mut e = Expiries::default();
    assert_eq!(due(&mut e, &[("cf", 10 * DAY)], 5 * DAY).len(), 1);
    // A new token under the same name, ending later.
    assert!(due(&mut e, &[("cf", 40 * DAY)], 6 * DAY).is_empty());
    assert_eq!(
        due(&mut e, &[("cf", 40 * DAY)], 34 * DAY),
        [("cf".to_string(), Expiry::Soon)]
    );
}

#[test]
fn a_token_found_expired_is_told_of_once_and_not_as_expiring_too() {
    let mut e = Expiries::default();
    assert_eq!(
        due(&mut e, &[("cf", 10 * DAY), ("other", 90 * DAY)], 11 * DAY),
        [("cf".to_string(), Expiry::Expired)]
    );
}

#[test]
fn what_was_told_of_expiries_survives_a_restart() {
    let mut e = Expiries::default();
    let t = [("cf", 10 * DAY)];
    assert_eq!(due(&mut e, &t, 4 * DAY).len(), 1);
    let saved = serde_json::to_string(&e).unwrap();
    let mut e: Expiries = serde_json::from_str(&saved).unwrap();
    assert!(due(&mut e, &t, 4 * DAY + 60).is_empty());
    assert_eq!(due(&mut e, &t, 10 * DAY).len(), 1, "expired is news");
    // A removed connection is forgotten.
    assert!(due(&mut e, &[], 11 * DAY).is_empty());
    let saved = serde_json::to_string(&e).unwrap();
    assert!(!saved.contains("cf"), "{saved}");
}

#[test]
fn memory_use_is_measured_against_dines_cap_or_else_the_machine() {
    let capped = Group {
        memory_mib: 900,
        cap_mib: Some(1000),
        cpu_usec: None,
    };
    assert_eq!(
        memory_used_pct(Some(capped), Some((16000, 15000))),
        Some(90)
    );
    let uncapped = Group {
        cap_mib: None,
        ..capped
    };
    assert_eq!(memory_used_pct(Some(uncapped), Some((1000, 50))), Some(95));
    assert_eq!(memory_used_pct(None, None), None);
}

#[test]
fn low_memory_is_told_once_after_two_high_samples_and_again_only_after_it_recovered() {
    let mut p = Pressure::default();
    let mut t = 0;
    let mut step = |p: &mut Pressure, pct| {
        t += MIN;
        p.observe(pct, t)
    };
    assert!(!step(&mut p, 95), "one spike is not pressure");
    assert!(step(&mut p, 95));
    assert!(!step(&mut p, 96), "told already");
    assert!(!step(&mut p, 85), "not yet recovered");
    assert!(!step(&mut p, 95));
    assert!(!step(&mut p, 70), "recovered");
    // High again soon after: within the hour since the last notice, quiet.
    assert!(!step(&mut p, 95));
    assert!(!step(&mut p, 95));
    let mut later = p.clone();
    assert!(later.observe(95, t + 61 * MIN));
}

#[test]
fn a_machine_is_offline_after_three_minutes_without_answer_and_back_once_it_answers() {
    let mut p = Presence::default();
    let t = 1_000_000;
    assert_eq!(p.answered("m2", t), None);
    assert_eq!(p.missed("m2", t + MIN), None);
    assert_eq!(p.missed("m2", t + 2 * MIN), None);
    assert_eq!(
        p.missed("m2", t + 3 * MIN),
        Some(Change::Offline { since_ms: t })
    );
    assert_eq!(p.missed("m2", t + 4 * MIN), None, "said once");
    assert_eq!(
        p.answered("m2", t + 10 * MIN),
        Some(Change::Back { since_ms: t })
    );
    assert_eq!(p.answered("m2", t + 11 * MIN), None);
}

#[test]
fn a_short_blip_says_nothing_either_way() {
    let mut p = Presence::default();
    p.answered("m2", 0);
    assert_eq!(p.missed("m2", MIN), None);
    assert_eq!(p.answered("m2", 2 * MIN), None);
}

#[test]
fn what_was_said_survives_a_restart() {
    let mut p = Presence::default();
    p.answered("m2", 0);
    p.missed("m2", 5 * MIN).unwrap();
    let saved = serde_json::to_string(&p).unwrap();
    let mut p: Presence = serde_json::from_str(&saved).unwrap();
    assert_eq!(p.missed("m2", 6 * MIN), None);
    assert_eq!(
        p.answered("m2", 7 * MIN),
        Some(Change::Back { since_ms: 0 })
    );
}

#[test]
fn one_machine_reports_on_each_other_so_owners_hear_it_once() {
    let fleet = ["c", "a", "b"].map(String::from);
    assert_eq!(reporter(&fleet, "c"), Some("a"));
    assert_eq!(reporter(&fleet, "a"), Some("b"), "not about itself");
    assert_eq!(reporter(&["a".to_owned()], "a"), None);
}
