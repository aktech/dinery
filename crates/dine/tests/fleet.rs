use dine::fleet::{Fleet, FleetError};
use iroh::SecretKey;

const RELAY: &str = "https://relay.example.com/";

struct World {
    machine: SecretKey,
    fleet: Fleet,
}

fn world() -> World {
    let machine = SecretKey::generate();
    let fleet = Fleet::genesis(&machine, "machine-a", RELAY, 1);
    World { machine, fleet }
}

#[test]
fn the_first_machine_and_the_clients_it_adds_are_members() {
    let mut w = world();
    let phone = SecretKey::generate().public();
    let stranger = SecretKey::generate().public();
    w.fleet.add_client(&w.machine, phone, "phone", 2).unwrap();

    assert!(w.fleet.is_machine(&w.machine.public()));
    assert!(w.fleet.is_client(&phone));
    assert!(!w.fleet.is_client(&stranger));
    assert!(!w.fleet.is_machine(&phone), "a client is not a machine");
}

#[test]
fn a_non_member_cannot_add_anyone() {
    let mut w = world();
    let outsider = SecretKey::generate();
    let friend = SecretKey::generate().public();
    assert!(matches!(
        w.fleet.add_client(&outsider, friend, "friend", 2),
        Err(FleetError::NotMember)
    ));
    assert!(!w.fleet.is_client(&friend));
}

#[test]
fn a_tampered_log_loses_the_tampered_op() {
    let mut w = world();
    let phone = SecretKey::generate().public();
    w.fleet.add_client(&w.machine, phone, "phone", 2).unwrap();
    let json = serde_json::to_string(&w.fleet).unwrap();
    let evil = SecretKey::generate().public();
    let tampered = json.replace(&phone.to_string(), &evil.to_string());
    let loaded: Fleet = serde_json::from_str(&tampered).unwrap();
    assert!(!loaded.is_client(&evil));
    assert!(!loaded.is_client(&phone));
    assert!(loaded.is_machine(&w.machine.public()));
}

#[test]
fn revoking_a_machine_also_drops_the_devices_it_added() {
    let mut w = world();
    let machine_b = SecretKey::generate();
    let tablet = SecretKey::generate().public();
    let phone = SecretKey::generate().public();
    w.fleet
        .add_machine(&w.machine, machine_b.public(), "machine-b", RELAY, 2)
        .unwrap();
    w.fleet.add_client(&machine_b, tablet, "tablet", 3).unwrap();
    w.fleet.add_client(&w.machine, phone, "phone", 4).unwrap();

    assert_eq!(
        w.fleet.would_drop(&machine_b.public()),
        vec![machine_b.public(), tablet]
    );
    w.fleet.revoke(&w.machine, machine_b.public(), 5).unwrap();

    assert!(!w.fleet.is_machine(&machine_b.public()));
    assert!(!w.fleet.is_client(&tablet));
    assert!(w.fleet.is_client(&phone));
    assert!(matches!(
        w.fleet
            .add_client(&machine_b, SecretKey::generate().public(), "x", 6),
        Err(FleetError::NotMember)
    ));
}

#[test]
fn a_client_key_cannot_vouch_for_anyone() {
    let mut w = world();
    let laptop = SecretKey::generate();
    w.fleet
        .add_client(&w.machine, laptop.public(), "laptop", 2)
        .unwrap();
    let friend = SecretKey::generate().public();
    assert!(matches!(
        w.fleet.add_client(&laptop, friend, "friend", 3),
        Err(FleetError::NotMember)
    ));
    assert!(matches!(
        w.fleet.revoke(&laptop, w.machine.public(), 3),
        Err(FleetError::Genesis | FleetError::NotMember)
    ));
    assert!(!w.fleet.is_client(&friend));
}

#[test]
fn only_a_machine_can_move_its_own_relay() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(
            &w.machine,
            b.public(),
            "machine-b",
            "https://relay-b.example.com/",
            2,
        )
        .unwrap();
    // Another member tries to pin b's relay somewhere else, far in the future.
    w.fleet
        .add_machine(
            &w.machine,
            b.public(),
            "machine-b",
            "https://evil.example.com/",
            u64::MAX,
        )
        .unwrap();
    assert_eq!(
        w.fleet.members().machines[&b.public()].1,
        "https://relay-b.example.com/"
    );
    w.fleet
        .add_machine(
            &b,
            b.public(),
            "machine-b",
            "https://relay-c.example.com/",
            3,
        )
        .unwrap();
    assert_eq!(
        w.fleet.members().machines[&b.public()].1,
        "https://relay-c.example.com/"
    );
}

#[test]
fn a_revoked_key_stays_revoked_even_if_added_again() {
    let mut w = world();
    let phone = SecretKey::generate().public();
    w.fleet.add_client(&w.machine, phone, "phone", 2).unwrap();
    w.fleet.revoke(&w.machine, phone, 3).unwrap();
    assert!(matches!(
        w.fleet.add_client(&w.machine, phone, "phone", 4),
        Err(FleetError::Revoked)
    ));
    assert!(!w.fleet.is_client(&phone));
}

#[test]
fn the_first_machine_cannot_be_revoked() {
    let mut w = world();
    let m = w.machine.public();
    assert!(matches!(
        w.fleet.revoke(&w.machine, m, 2),
        Err(FleetError::Genesis)
    ));
}

#[test]
fn merging_logs_in_any_order_gives_the_same_members() {
    let mut a = world();
    let mut b = Fleet::from_json(&serde_json::to_string(&a.fleet).unwrap()).unwrap();
    let second = SecretKey::generate();
    a.fleet
        .add_machine(&a.machine, second.public(), "machine-b", RELAY, 2)
        .unwrap();
    b.add_machine(&a.machine, second.public(), "machine-b", RELAY, 2)
        .unwrap();
    let phone = SecretKey::generate().public();
    let laptop = SecretKey::generate().public();
    a.fleet.add_client(&a.machine, phone, "phone", 3).unwrap();
    b.add_client(&second, laptop, "laptop", 3).unwrap();
    b.revoke(&second, phone, 4).ok();

    let mut ab = a.fleet.clone();
    ab.merge(&b).unwrap();
    let mut ba = b.clone();
    ba.merge(&a.fleet).unwrap();
    assert_eq!(ab.members(), ba.members());
    assert!(ab.is_client(&laptop));
    assert!(ab.is_machine(&second.public()));
}

#[test]
fn logs_from_another_fleet_do_not_merge() {
    let mut a = world();
    let b = world();
    assert!(matches!(
        a.fleet.merge(&b.fleet),
        Err(FleetError::OtherFleet)
    ));
}

#[test]
fn a_machine_can_announce_a_new_relay() {
    let mut w = world();
    let m = w.machine.public();
    w.fleet
        .add_machine(
            &w.machine,
            m,
            "machine-a",
            "https://new-relay.example.com/",
            5,
        )
        .unwrap();
    assert_eq!(
        w.fleet.members().machines[&m].1,
        "https://new-relay.example.com/"
    );
}

#[test]
fn a_joined_machine_can_add_devices_that_the_first_machine_accepts() {
    let mut a = world();
    let b = SecretKey::generate();
    a.fleet
        .add_machine(&a.machine, b.public(), "machine-b", RELAY, 2)
        .unwrap();
    let mut on_b = Fleet::from_json(&serde_json::to_string(&a.fleet).unwrap()).unwrap();
    let phone = SecretKey::generate().public();
    on_b.add_client(&b, phone, "phone", 3).unwrap();
    a.fleet.merge(&on_b).unwrap();
    assert!(a.fleet.is_client(&phone));
}

#[test]
fn the_answering_machine_is_listed_first() {
    let mut w = world();
    let others: Vec<_> = (0..4).map(|_| SecretKey::generate().public()).collect();
    for (i, k) in others.iter().enumerate() {
        w.fleet
            .add_machine(&w.machine, *k, "other", RELAY, 2 + i as u64)
            .unwrap();
    }
    for me in others.iter().chain([&w.machine.public()]) {
        let machines = w.fleet.members().machines_from(me);
        assert_eq!(machines.len(), 5);
        assert_eq!(&machines[0].0, me);
    }
}

#[test]
fn a_machine_renames_itself_and_keeps_its_relay() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(
            &w.machine,
            b.public(),
            "machine-b",
            "https://relay-b.example.com/",
            2,
        )
        .unwrap();
    assert_eq!(w.fleet.rename(&b, "  build box ", 3).unwrap(), "build box");
    assert_eq!(
        w.fleet.members().machines[&b.public()],
        ("build box".into(), "https://relay-b.example.com/".into())
    );
    w.fleet.rename(&w.machine, "machine-b", 3).unwrap();
    assert_eq!(
        w.fleet.members().machines[&w.machine.public()].0,
        "machine-b"
    );
}

#[test]
fn the_latest_rename_wins_even_within_one_second() {
    let mut w = world();
    for name in ["zulu", "alpha", "mike"] {
        w.fleet.rename(&w.machine, name, 5).unwrap();
    }
    assert_eq!(w.fleet.members().machines[&w.machine.public()].0, "mike");
}

#[test]
fn moving_the_relay_keeps_the_name_and_a_rename_keeps_the_relay() {
    let mut w = world();
    w.fleet.rename(&w.machine, "machine-b", 5).unwrap();
    w.fleet
        .move_relay(&w.machine, "https://relay-2.example.com/", 5)
        .unwrap();
    let me = w.machine.public();
    assert_eq!(
        w.fleet.members().machines[&me],
        ("machine-b".into(), "https://relay-2.example.com/".into())
    );
    w.fleet.rename(&w.machine, "Paris", 5).unwrap();
    assert_eq!(
        w.fleet.members().machines[&me].1,
        "https://relay-2.example.com/"
    );
}

#[test]
fn a_rename_reaches_every_log_it_merges_into() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "b", RELAY, 2)
        .unwrap();
    let mut on_b = w.fleet.clone();
    on_b.rename(&b, "studio", 3).unwrap();
    w.fleet.merge(&on_b).unwrap();
    assert_eq!(w.fleet.members().machines[&b.public()].0, "studio");
    // The rename is an add the machine signed for itself, the op every
    // version of dine already reads: nothing new on the wire.
    let json = serde_json::to_string(&on_b).unwrap();
    assert!(!json.contains("rename"), "{json}");
}

#[test]
fn names_are_short_plain_and_unique_in_the_fleet() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "studio", RELAY, 2)
        .unwrap();
    let long = "x".repeat(33);
    for bad in [
        "",
        "   ",
        &long,
        "a/b",
        "tab\there",
        "emoji \u{1F600}",
        "<b>",
    ] {
        assert!(
            matches!(
                w.fleet.rename(&w.machine, bad, 3),
                Err(FleetError::BadName(_))
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        w.fleet.rename(&w.machine, "Studio", 3),
        Err(FleetError::NameTaken(_))
    ));
    assert_eq!(
        w.fleet.members().machines[&w.machine.public()].0,
        "machine-a"
    );
    for good in ["Lab", "mac-mini_2", "eu.west 1", "Zürich"] {
        assert_eq!(w.fleet.rename(&w.machine, good, 3).unwrap(), good);
    }
    assert!(matches!(
        w.fleet.rename(&SecretKey::generate(), "x", 3),
        Err(FleetError::NotMember)
    ));
}

const OWN_RELAY: &str = "https://relay.example.com";

#[test]
fn a_fleet_relay_set_on_one_machine_reaches_every_log_it_merges_into() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "machine-b", RELAY, 2)
        .unwrap();
    let mut on_b = w.fleet.clone();
    assert_eq!(w.fleet.relay(), None, "no fleet relay until one is set");

    w.fleet.set_relay(&w.machine, Some(OWN_RELAY), 3).unwrap();
    assert_eq!(w.fleet.relay().as_deref(), Some(OWN_RELAY));

    on_b.merge(&w.fleet).unwrap();
    assert_eq!(on_b.relay().as_deref(), Some(OWN_RELAY));
    let reloaded = Fleet::from_json(&serde_json::to_string(&on_b).unwrap()).unwrap();
    assert_eq!(reloaded.relay().as_deref(), Some(OWN_RELAY), "kept on disk");
}

#[test]
fn the_latest_fleet_relay_wins_and_a_reset_clears_it() {
    let mut w = world();
    w.fleet.set_relay(&w.machine, Some(OWN_RELAY), 5).unwrap();
    // Set again within the same second: still the newer one.
    w.fleet
        .set_relay(&w.machine, Some("https://relay2.example.com"), 5)
        .unwrap();
    assert_eq!(
        w.fleet.relay().as_deref(),
        Some("https://relay2.example.com")
    );
    w.fleet.set_relay(&w.machine, None, 1).unwrap();
    assert_eq!(w.fleet.relay(), None);
}

#[test]
fn only_a_machine_of_the_fleet_sets_its_relay() {
    let mut w = world();
    let phone = SecretKey::generate();
    w.fleet
        .add_client(&w.machine, phone.public(), "phone", 2)
        .unwrap();
    for key in [phone, SecretKey::generate()] {
        assert!(matches!(
            w.fleet.set_relay(&key, Some(OWN_RELAY), 3),
            Err(FleetError::NotMember)
        ));
    }
    assert_eq!(w.fleet.relay(), None);
}

#[test]
fn a_relay_set_by_a_machine_since_revoked_no_longer_counts() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "machine-b", RELAY, 2)
        .unwrap();
    w.fleet.set_relay(&w.machine, Some(OWN_RELAY), 3).unwrap();
    w.fleet
        .set_relay(&b, Some("https://elsewhere.example.com"), 4)
        .unwrap();
    assert_eq!(
        w.fleet.relay().as_deref(),
        Some("https://elsewhere.example.com")
    );
    w.fleet.revoke(&w.machine, b.public(), 5).unwrap();
    assert_eq!(w.fleet.relay().as_deref(), Some(OWN_RELAY));
}

#[test]
fn a_forged_fleet_relay_is_dropped_on_load() {
    let mut w = world();
    let own = "https://own-relay.example.com";
    w.fleet.set_relay(&w.machine, Some(own), 3).unwrap();
    let json = serde_json::to_string(&w.fleet)
        .unwrap()
        .replace(own, "https://evil.example.com");
    let loaded = Fleet::from_json(&json).unwrap();
    assert_eq!(loaded.relay(), None, "the signature no longer matches");
}

#[test]
fn a_log_without_a_fleet_relay_is_written_as_before() {
    let w = world();
    let json = serde_json::to_string(&w.fleet).unwrap();
    assert!(!json.contains("relays"), "{json}");
    assert!(Fleet::from_json(&json).unwrap().relay().is_none());
}

#[test]
fn members_are_the_current_machines_and_devices_only() {
    let mut w = world();
    let phone = SecretKey::generate().public();
    w.fleet.add_client(&w.machine, phone, "phone", 2).unwrap();
    assert!(w.fleet.is_member(&w.machine.public()));
    assert!(w.fleet.is_member(&phone));
    assert!(!w.fleet.is_member(&SecretKey::generate().public()));
    w.fleet.revoke(&w.machine, phone, 3).unwrap();
    assert!(!w.fleet.is_member(&phone));
}

#[test]
fn the_first_machine_is_the_control_plane_until_another_takes_it() {
    let mut w = world();
    assert_eq!(w.fleet.control_plane(), Some(w.machine.public()));
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "machine-b", RELAY, 2)
        .unwrap();
    assert_eq!(w.fleet.control_plane(), Some(w.machine.public()));

    w.fleet.set_control_plane(&b, 3).unwrap();
    assert_eq!(w.fleet.control_plane(), Some(b.public()));

    // Every member reads the same answer from a merged log, in any order.
    let mut other = Fleet::from_json(&serde_json::to_string(&w.fleet).unwrap()).unwrap();
    other.merge(&w.fleet).unwrap();
    assert_eq!(other.control_plane(), Some(b.public()));

    // Taking it back later wins, even within the same second.
    w.fleet.set_control_plane(&w.machine, 3).unwrap();
    assert_eq!(w.fleet.control_plane(), Some(w.machine.public()));
}

#[test]
fn a_revoked_control_plane_falls_back_to_the_first_machine_and_outsiders_cannot_claim_it() {
    let mut w = world();
    let b = SecretKey::generate();
    w.fleet
        .add_machine(&w.machine, b.public(), "machine-b", RELAY, 2)
        .unwrap();
    w.fleet.set_control_plane(&b, 3).unwrap();
    w.fleet.revoke(&w.machine, b.public(), 4).unwrap();
    assert_eq!(w.fleet.control_plane(), Some(w.machine.public()));

    let outsider = SecretKey::generate();
    assert!(matches!(
        w.fleet.set_control_plane(&outsider, 5),
        Err(FleetError::NotMember)
    ));
    assert_eq!(w.fleet.control_plane(), Some(w.machine.public()));
}
