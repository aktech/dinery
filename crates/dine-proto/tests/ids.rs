use dine_proto::{AgentId, WorkspaceId};

#[test]
fn agent_ids_parse_and_print_the_same() {
    for s in ["abcd1234", "abcd1234.1", "0000zzzz.42"] {
        assert_eq!(s.parse::<AgentId>().unwrap().to_string(), s);
    }
}

#[test]
fn hostile_ids_are_rejected() {
    for s in [
        "",
        "../../etc",
        "ABCD1234",
        "abcd123",
        "abcd12345",
        "abcd1234.",
        "abcd1234.0",
        "abcd1234.01",
        "abcd1234.-1",
        "abcd1234.1.2",
        "abcd 234",
        "abcd/234",
    ] {
        assert!(s.parse::<AgentId>().is_err(), "{s:?} parsed");
    }
    assert!(serde_json::from_str::<WorkspaceId>("\"../x/abcd\"").is_err());
}

#[test]
fn sandbox_name_is_prefixed() {
    let id: WorkspaceId = "abcd1234".parse().unwrap();
    assert_eq!(id.sandbox_name(), "dine-abcd1234");
}
