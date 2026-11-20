use dine::pairing::{BURN_AFTER, CODE_TTL, PairError, Pairings};
use std::time::{Duration, Instant};

#[test]
fn a_code_works_once() {
    let mut p = Pairings::default();
    let now = Instant::now();
    let code = p.create(now);
    assert!(code.len() >= 26, "at least 128 bits: {code}");
    assert!(p.redeem(&code, now).is_ok());
    assert!(matches!(p.redeem(&code, now), Err(PairError::Invalid)));
}

#[test]
fn a_code_expires() {
    let mut p = Pairings::default();
    let now = Instant::now();
    let code = p.create(now);
    assert!(matches!(
        p.redeem(&code, now + CODE_TTL + Duration::from_secs(1)),
        Err(PairError::Invalid)
    ));
}

#[test]
fn wrong_guesses_burn_every_open_code() {
    let mut p = Pairings::default();
    let now = Instant::now();
    let code = p.create(now);
    for _ in 0..BURN_AFTER {
        assert!(p.redeem("aaaaaaaaaaaaaaaaaaaaaaaaaa", now).is_err());
    }
    assert!(
        matches!(p.redeem(&code, now), Err(PairError::Invalid)),
        "the real code burned too"
    );
    let fresh = p.create(now);
    assert!(p.redeem(&fresh, now).is_ok(), "new codes work after a burn");
}

#[test]
fn codes_are_unique() {
    let mut p = Pairings::default();
    let now = Instant::now();
    let a = p.create(now);
    let b = p.create(now);
    assert_ne!(a, b);
    assert!(p.redeem(&b, now).is_ok());
    assert!(p.redeem(&a, now).is_ok());
}

#[test]
fn old_wrong_guesses_do_not_burn_a_new_code() {
    let mut p = Pairings::default();
    let now = Instant::now();
    for _ in 0..BURN_AFTER - 1 {
        let _ = p.redeem("bbbbbbbbbbbbbbbbbbbbbbbbbb", now);
    }
    let code = p.create(now);
    let _ = p.redeem("cccccccccccccccccccccccccc", now);
    assert!(
        p.redeem(&code, now).is_ok(),
        "one typo after a fresh code must not burn it"
    );
}
