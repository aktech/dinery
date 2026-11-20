use dine::schedule_time::{local_to_unix, unix_to_local, zone_ok};

#[test]
fn a_wall_clock_time_means_the_owners_zone() {
    // 09:00 in Lisbon in winter is 09:00 UTC; in summer it is 08:00 UTC.
    assert_eq!(
        local_to_unix("2026-11-24 09:00", "Europe/Lisbon").unwrap(),
        1_795_510_800
    );
    assert_eq!(
        local_to_unix("2026-07-01 09:00", "Europe/Lisbon").unwrap(),
        1_782_892_800
    );
    assert_eq!(
        local_to_unix("2026-11-24T09:00", "UTC").unwrap(),
        1_795_510_800
    );
    assert_eq!(
        local_to_unix("2026-11-24 09:00:30", "UTC").unwrap(),
        1_795_510_830
    );
}

#[test]
fn bad_times_and_zones_say_so() {
    assert!(local_to_unix("tomorrow", "UTC").is_err());
    assert!(local_to_unix("2026-11-24 09:00", "Mars/Olympus").is_err());
    assert!(zone_ok("Europe/Lisbon"));
    assert!(!zone_ok("Mars/Olympus"));
}

#[test]
fn a_time_prints_in_the_zone_with_its_name() {
    assert_eq!(
        unix_to_local(1_782_892_800, "Europe/Lisbon"),
        "2026-07-01 09:00 WEST"
    );
    assert_eq!(
        unix_to_local(1_795_510_800, "Europe/Lisbon"),
        "2026-11-24 09:00 WET"
    );
}
