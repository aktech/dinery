//! Phone numbers agents ask to call, and the owner's call limits.

use dine_proto::calls::{HARD_MAX_MINUTES, Limits, normalize_number, valid_number};

#[test]
fn numbers_people_type_become_e164() {
    for (typed, e164) in [
        ("+44 20 7946 0123", "+442079460123"),
        ("+1 (415) 555-0100", "+14155550100"),
        ("+33.1.23.45.67.89", "+33123456789"),
        ("  +442079460123 ", "+442079460123"),
    ] {
        assert_eq!(normalize_number(typed).as_deref(), Some(e164), "{typed}");
    }
}

#[test]
fn numbers_without_a_country_code_or_with_anything_else_are_refused() {
    for bad in [
        "020 7946 0123",   // no country code: which country is it?
        "+0 20 7946 0123", // no country code starts with 0
        "+44 20 7946 0123 ext 2",
        "+44207;rm -rf",
        "+123",              // too short
        "+1234567890123456", // longer than E.164 allows
        "tel:+442079460123",
        "",
    ] {
        assert_eq!(normalize_number(bad), None, "{bad}");
        assert!(!valid_number(bad), "{bad}");
    }
}

#[test]
fn limits_stay_within_hard_bounds() {
    assert!(Limits::default().validate().is_ok());
    let over = Limits {
        max_minutes: HARD_MAX_MINUTES + 1,
        ..Limits::default()
    };
    assert!(over.validate().is_err());
    for bad in [
        Limits {
            max_minutes: 0,
            ..Limits::default()
        },
        Limits {
            per_day: 0,
            ..Limits::default()
        },
        Limits {
            daily_spend_usd: 0,
            ..Limits::default()
        },
        Limits {
            daily_spend_usd: 101,
            ..Limits::default()
        },
    ] {
        assert!(bad.validate().is_err(), "{bad:?}");
    }
}
