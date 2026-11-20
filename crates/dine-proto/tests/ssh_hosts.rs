//! The hosts an SSH key may be used for.
use dine_proto::ssh::{SshHost, ssh_hosts};

fn host(s: &str) -> SshHost {
    s.parse().unwrap_or_else(|e| panic!("{s:?}: {e}"))
}

#[test]
fn a_host_is_an_optional_user_a_name_address_or_range_and_an_optional_port() {
    for (given, kept) in [
        ("lab.example.com", "lab.example.com"),
        ("Lab.Example.com:2222", "lab.example.com:2222"),
        ("git@git.example.org", "git@git.example.org"),
        ("10.0.0.10", "10.0.0.10"),
        ("10.0.0.0/24", "10.0.0.0/24"),
        ("alice@10.0.0.5:22", "alice@10.0.0.5"),
        ("[fd00::5]:2200", "[fd00::5]:2200"),
        ("fd00::/8", "fd00::/8"),
        ("*.lab.example.com", "*.lab.example.com"),
    ] {
        assert_eq!(host(given).to_string(), kept, "{given}");
    }
    for bad in [
        "",
        "nas",
        "a b.example.com",
        "host.example.com:0",
        "host.example.com:99999",
        "@host.example.com",
        "al ice@host.example.com",
        "10.0.0.0/33",
        "*.com",
        "host.example.com,other.example.com",
        "host.example.com:22:22",
    ] {
        assert!(bad.parse::<SshHost>().is_err(), "{bad:?}");
    }
}

#[test]
fn a_host_matches_the_same_name_an_address_in_its_range_and_its_port_and_user() {
    let h = host("lab.example.com");
    assert!(h.matches("anyone", "LAB.example.com", 22));
    assert!(!h.matches("anyone", "lab.example.com", 2222));
    assert!(!h.matches("anyone", "other.example.com", 22));

    let net = host("10.0.0.0/24");
    assert!(net.matches("root", "10.0.0.77", 22));
    assert!(!net.matches("root", "10.0.1.1", 22));
    assert!(!net.matches("root", "lab.example.com", 22));

    let user = host("git@git.example.org:2222");
    assert!(user.matches("git", "git.example.org", 2222));
    assert!(!user.matches("root", "git.example.org", 2222));

    let wild = host("*.lab.example.com");
    assert!(wild.matches("x", "nas.lab.example.com", 22));
    assert!(!wild.matches("x", "lab.example.com", 22));
}

#[test]
fn a_list_of_hosts_is_tidied_and_capped() {
    assert_eq!(
        ssh_hosts(&[
            " Lab.example.com ".into(),
            "lab.example.com:22".into(),
            "10.0.0.0/8".into(),
        ])
        .unwrap(),
        ["lab.example.com", "10.0.0.0/8"]
    );
    assert!(ssh_hosts(&["nas".into()]).is_err());
    let many: Vec<String> = (0..65).map(|i| format!("h{i}.example.com")).collect();
    assert!(ssh_hosts(&many).is_err());
}
