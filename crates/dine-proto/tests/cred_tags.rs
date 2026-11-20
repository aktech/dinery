//! The words a person tags credentials with.
use dine_proto::cred_tags;

#[test]
fn tags_are_short_lowercase_words_each_once() {
    assert_eq!(
        cred_tags(&[
            " Work ".into(),
            "finance".into(),
            "work".into(),
            "side-project_2".into()
        ])
        .unwrap(),
        ["work", "finance", "side-project_2"]
    );
    assert_eq!(cred_tags(&[]).unwrap(), Vec::<String>::new());
    for bad in ["", "two words", "a/b", &"x".repeat(33), "émoji✨"] {
        assert!(cred_tags(&[bad.into()]).is_err(), "{bad:?}");
    }
    let many: Vec<String> = (0..17).map(|i| format!("t{i}")).collect();
    assert!(cred_tags(&many).is_err());
}

#[test]
fn a_credential_from_a_dine_before_tags_has_none() {
    let c: dine_proto::CredentialInfo =
        serde_json::from_str(r#"{"name":"github","env":"GH_TOKEN","hosts":["github.com"]}"#)
            .unwrap();
    assert!(c.tags.is_empty());
}
