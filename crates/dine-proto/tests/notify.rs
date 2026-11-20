//! Notification settings: what each kind does by default, and settings
//! saved before agents could send messages.

use dine_proto::notify::{Channel, EventKind, Notify, Prefs};

#[test]
fn agent_messages_go_everywhere_by_default_and_platform_events_only_to_the_bell() {
    let p = Prefs::default();
    assert_eq!(
        p.channels(EventKind::Message)
            .into_iter()
            .collect::<Vec<_>>(),
        [Channel::Email, Channel::InApp, Channel::Push]
    );
    // A device let into the fleet is news for every channel: if someone
    // else did it, the owner must hear at once (docs/pairing.md).
    assert_eq!(
        p.channels(EventKind::DeviceAdded)
            .into_iter()
            .collect::<Vec<_>>(),
        [Channel::Email, Channel::InApp, Channel::Push]
    );
    for kind in EventKind::ALL
        .into_iter()
        .filter(|k| k.is_platform() && *k != EventKind::DeviceAdded)
    {
        assert!(!p.wants(kind, Channel::Email), "{kind:?} emails by default");
        assert!(!p.wants(kind, Channel::Push), "{kind:?} pushes by default");
        assert!(p.wants(kind, Channel::InApp), "{kind:?} is not in the bell");
    }
    assert!(!EventKind::Message.is_platform());
}

#[test]
fn settings_saved_before_lose_email_and_push_for_platform_events_once() {
    // As an older dine saved them: three channels on for needs input and
    // failures, push only for finished.
    let old = r#"{"people":{"bob@example.com":{"events":{
        "needs_input":["email","in_app","push"],
        "agent_failed":["email","in_app"],
        "finished":["push"]}}}}"#;
    let n: Notify = serde_json::from_str(old).unwrap();
    let bob = n.prefs("bob@example.com");
    assert_eq!(
        bob.channels(EventKind::NeedsInput)
            .into_iter()
            .collect::<Vec<_>>(),
        [Channel::InApp]
    );
    assert_eq!(
        bob.channels(EventKind::AgentFailed)
            .into_iter()
            .collect::<Vec<_>>(),
        [Channel::InApp]
    );
    assert!(bob.channels(EventKind::Finished).is_empty());

    // Opting back in afterwards is kept across saving and reading again.
    let mut n = n;
    let again = bob.with(EventKind::NeedsInput, Channel::Email, true);
    n.people.insert("bob@example.com".into(), again);
    let read: Notify = serde_json::from_str(&serde_json::to_string(&n).unwrap()).unwrap();
    assert!(
        read.prefs("bob@example.com")
            .wants(EventKind::NeedsInput, Channel::Email)
    );
}
