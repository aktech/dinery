//! Once the fleet has its own relay, nothing dine builds or dials uses
//! n0's relays: not the endpoint's relay map, and not a peer's address,
//! even when the peer still announces an n0 relay.
use dine::net::{self, dial_addr};
use dine_proto::MachineInfo;
use iroh::{RelayUrl, SecretKey};

const FLEET: &str = "https://relay.example.com/";
const N0: &str = "https://euc1-1.relay.n0.iroh.link/";

fn is_n0(u: &RelayUrl) -> bool {
    u.host_str().is_some_and(|h| h.ends_with(".n0.iroh.link"))
}

#[test]
fn an_endpoint_built_with_a_fleet_relay_has_no_n0_relay() {
    for env in [None, Some(N0), Some("https://other.example.com")] {
        let relays = net::relays_from(Some(FLEET), env).unwrap();
        assert_eq!(relays, vec![FLEET.parse::<RelayUrl>().unwrap()], "{env:?}");
    }
}

#[test]
fn without_a_fleet_relay_dine_relay_then_n0_are_used() {
    let own = "https://other.example.com/";
    assert_eq!(
        net::relays_from(None, Some(own)).unwrap(),
        vec![own.parse::<RelayUrl>().unwrap()]
    );
    let defaults = net::relays_from(None, None).unwrap();
    assert!(
        !defaults.is_empty() && defaults.iter().all(is_n0),
        "{defaults:?}"
    );
}

#[test]
fn a_peer_that_still_announces_n0_is_dialed_through_the_fleet_relay_only() {
    let m = MachineInfo {
        id: SecretKey::generate().public().to_string(),
        name: "machine-b".into(),
        relay: N0.into(),
    };
    let via: RelayUrl = FLEET.parse().unwrap();
    let addr = dial_addr(&m, Some(&via)).unwrap();
    let relays: Vec<_> = addr.relay_urls().cloned().collect();
    assert_eq!(relays, vec![via]);

    // With no fleet relay, a peer is dialed where it announced itself.
    let addr = dial_addr(&m, None).unwrap();
    let relays: Vec<_> = addr.relay_urls().cloned().collect();
    assert_eq!(relays, vec![N0.parse::<RelayUrl>().unwrap()]);
}
