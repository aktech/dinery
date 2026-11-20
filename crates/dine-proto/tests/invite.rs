use dine_proto::{MachineInfo, PairLink};

fn link() -> PairLink {
    PairLink {
        machine: MachineInfo {
            id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            name: "machine-a".into(),
            relay: "https://euc1-1.relay.n0.iroh.link/".into(),
        },
        code: "q3k5a7m2p9w4x6z8c1v3b5n7l2".into(),
    }
}

#[test]
fn an_invite_survives_the_join_token() {
    let l = link();
    let token = l.to_token();
    assert!(token.starts_with("dine-invite-"));
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
        "{token}"
    );
    assert_eq!(PairLink::from_token(&format!("  {token}\n")).unwrap(), l);
}

#[test]
fn malformed_tokens_are_rejected() {
    for t in [
        "",
        "dine-invite-",
        "dine-invite-!!!",
        "other-abc",
        "dine-invite-eyJ9",
    ] {
        assert!(PairLink::from_token(t).is_err(), "{t:?}");
    }
}
