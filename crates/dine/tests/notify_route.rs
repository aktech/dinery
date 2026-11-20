//! Which notices reach whom on which channel, and the outbox that keeps
//! them across restarts.

use dine::notify::outbox::{Batch, Entry, MAIL_GAP_MS, MAILS_PER_HOUR, Outbox, State};
use dine::notify::{Audience, Delivery, route};
use dine_proto::notify::{Channel, EventKind, Notice, Notify, OWNER, Prefs, Security, Smtp};
use dine_proto::profile::Role;
use std::collections::BTreeMap;

fn smtp() -> Smtp {
    Smtp {
        host: "smtp.example.com".into(),
        port: 587,
        security: Security::StartTls,
        username: "dine@example.com".into(),
        from: "dine@example.com".into(),
        machine: "m-1".into(),
    }
}

fn users() -> BTreeMap<String, Role> {
    [
        ("alice@example.com".to_owned(), Role::Owner),
        ("bob@example.com".to_owned(), Role::Member),
        ("carol@example.com".to_owned(), Role::Viewer),
    ]
    .into()
}

fn channels_of(ds: &[Delivery], who: &str) -> Vec<Channel> {
    ds.iter()
        .filter(|d| d.subject == who)
        .map(|d| d.channel)
        .collect()
}

#[test]
fn a_members_agent_message_reaches_only_that_member_on_every_default_channel() {
    let n = Notify {
        smtp: Some(smtp()),
        ..Default::default()
    };
    let ds = route(
        &Audience::Person("bob@example.com".into()),
        EventKind::Message,
        &users(),
        &n,
    );
    assert_eq!(
        channels_of(&ds, "bob@example.com"),
        [Channel::Email, Channel::InApp, Channel::Push]
    );
    assert_eq!(ds.len(), 3, "nobody else: {ds:?}");
    let mail = ds.iter().find(|d| d.channel == Channel::Email).unwrap();
    assert_eq!(mail.address.as_deref(), Some("bob@example.com"));
}

#[test]
fn platform_events_reach_only_the_bell_until_a_person_turns_email_on() {
    let mut n = Notify {
        smtp: Some(smtp()),
        ..Default::default()
    };
    let bob = Audience::Person("bob@example.com".into());
    for kind in [
        EventKind::Finished,
        EventKind::NeedsInput,
        EventKind::RunFinished,
    ] {
        let ds = route(&bob, kind, &users(), &n);
        assert_eq!(channels_of(&ds, "bob@example.com"), [Channel::InApp]);
    }
    n.people.insert(
        "bob@example.com".into(),
        Prefs::default().with(EventKind::Finished, Channel::Email, true),
    );
    let ds = route(&bob, EventKind::Finished, &users(), &n);
    assert_eq!(
        channels_of(&ds, "bob@example.com"),
        [Channel::Email, Channel::InApp]
    );
    // Turning one channel off keeps the other defaults of that kind.
    n.people.insert(
        "bob@example.com".into(),
        Prefs::default().with(EventKind::Message, Channel::Email, false),
    );
    let ds = route(&bob, EventKind::Message, &users(), &n);
    assert_eq!(
        channels_of(&ds, "bob@example.com"),
        [Channel::InApp, Channel::Push]
    );
}

#[test]
fn machine_notices_go_to_listed_owners_and_the_owners_devices_never_to_members() {
    let mut n = Notify {
        smtp: Some(smtp()),
        ..Default::default()
    };
    n.people.insert(
        OWNER.into(),
        Prefs::default().with(EventKind::MachineOffline, Channel::Email, true),
    );
    n.people.insert(
        "alice@example.com".into(),
        Prefs::default().with(EventKind::MachineOffline, Channel::Email, true),
    );
    let ds = route(&Audience::Owners, EventKind::MachineOffline, &users(), &n);
    assert_eq!(
        channels_of(&ds, "alice@example.com"),
        [Channel::Email, Channel::InApp]
    );
    assert_eq!(
        channels_of(&ds, OWNER),
        [Channel::InApp],
        "the devices gave no address, so no email: {ds:?}"
    );
    assert!(channels_of(&ds, "bob@example.com").is_empty());
    n.people.insert(
        OWNER.into(),
        Prefs {
            address: Some("ops@example.org".into()),
            ..Prefs::default().with(EventKind::MachineOffline, Channel::Email, true)
        },
    );
    let ds = route(&Audience::Owners, EventKind::MachineOffline, &users(), &n);
    let owner = ds.iter().find(|d| d.subject == OWNER).unwrap();
    assert_eq!(owner.address.as_deref(), Some("ops@example.org"));
}

#[test]
fn no_email_without_a_mail_server_and_none_for_someone_taken_off_the_list() {
    let n = Notify::default();
    let ds = route(
        &Audience::Person("bob@example.com".into()),
        EventKind::Message,
        &users(),
        &n,
    );
    assert_eq!(
        channels_of(&ds, "bob@example.com"),
        [Channel::InApp, Channel::Push]
    );
    let gone = route(
        &Audience::Person("dave@example.com".into()),
        EventKind::Message,
        &users(),
        &n,
    );
    assert!(gone.is_empty());
}

fn notice(id: &str, at_ms: u64) -> Notice {
    Notice {
        id: id.into(),
        kind: EventKind::NeedsInput,
        at_ms,
        machine: "m".into(),
        title: "fix-login".into(),
        text: String::new(),
        link: "/a/m/abcdefgh".into(),
        untrusted: false,
    }
}

fn mail(id: &str, now: u64) -> Entry {
    Entry::new(
        notice(id, now),
        "alice@example.com",
        Channel::Email,
        Some("alice@example.com".into()),
        now,
    )
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dine-outbox-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("outbox.json")
}

#[test]
fn an_entry_survives_a_restart_and_is_sent_once() {
    let path = tmp("restart");
    let t = 1_000_000;
    let mut o = Outbox::open(&path);
    assert_eq!(o.add(vec![mail("n1", t)], t).unwrap(), 1);
    drop(o);
    // dined restarts before sending: the email is still due.
    let mut o = Outbox::open(&path);
    let due = o.due(t, true);
    assert_eq!(due.len(), 1);
    o.sent(&due[0].keys(), t).unwrap();
    // Restarts again, and the same happening is seen again: nothing new.
    let mut o = Outbox::open(&path);
    assert_eq!(o.add(vec![mail("n1", t + 5)], t + 5).unwrap(), 0);
    assert!(o.due(t + MAIL_GAP_MS * 10, true).is_empty());
}

#[test]
fn a_burst_within_a_minute_becomes_one_digest_after_the_first_email() {
    let path = tmp("digest");
    let t = 5_000_000;
    let mut o = Outbox::open(&path);
    o.add(vec![mail("first", t)], t).unwrap();
    let due = o.due(t, true);
    o.sent(&due[0].keys(), t).unwrap();
    let burst: Vec<Entry> = (0..8)
        .map(|i| mail(&format!("b{i}"), t + 1000 + i))
        .collect();
    o.add(burst, t + 2000).unwrap();
    assert!(
        o.due(t + 30_000, true).is_empty(),
        "within the gap, nothing goes"
    );
    let due = o.due(t + MAIL_GAP_MS, true);
    match due.as_slice() {
        [Batch::Mail { address, entries }] => {
            assert_eq!(address, "alice@example.com");
            assert_eq!(entries.len(), 8);
        }
        other => panic!("expected one digest, got {other:?}"),
    }
}

#[test]
fn an_address_gets_at_most_the_hourly_cap() {
    let path = tmp("cap");
    let mut o = Outbox::open(&path);
    let mut t = 10_000_000;
    let mut sent = 0;
    for i in 0..(MAILS_PER_HOUR + 5) {
        o.add(vec![mail(&format!("n{i}"), t)], t).unwrap();
        for b in o.due(t, true) {
            o.sent(&b.keys(), t).unwrap();
            sent += 1;
        }
        t += MAIL_GAP_MS;
    }
    assert_eq!(sent, MAILS_PER_HOUR);
}

#[test]
fn a_machine_without_the_password_relays_email_at_once() {
    let path = tmp("relay");
    let t = 1_000;
    let mut o = Outbox::open(&path);
    o.add(vec![mail("a", t), mail("b", t)], t).unwrap();
    match o.due(t, false).as_slice() {
        [Batch::Relay(es)] => assert_eq!(es.len(), 2),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_failed_email_is_tried_later_and_a_refused_one_is_given_up() {
    let path = tmp("retry");
    let t = 1_000;
    let mut o = Outbox::open(&path);
    o.add(vec![mail("a", t), mail("b", t)], t).unwrap();
    let keys = o.due(t, true)[0].keys();
    o.failed(&keys[..1], "connection refused", false, t)
        .unwrap();
    o.failed(&keys[1..], "550 no such user", true, t).unwrap();
    assert!(o.due(t + 1, true).is_empty(), "not straight away");
    let later = o.due(t + 60_000, true);
    assert_eq!(
        later.iter().flat_map(|b| b.keys()).collect::<Vec<_>>(),
        keys[..1]
    );
    let gave_up = Outbox::open(&path)
        .entries()
        .iter()
        .filter(|e| matches!(e.state, State::GaveUp { .. }))
        .count();
    assert_eq!(gave_up, 1);
}

#[test]
fn an_unreadable_outbox_is_kept_aside_not_overwritten() {
    let path = tmp("bad");
    std::fs::write(&path, b"{not json").unwrap();
    let o = Outbox::open(&path);
    assert!(o.entries().is_empty());
    assert_eq!(
        std::fs::read(path.with_extension("bad")).unwrap(),
        b"{not json"
    );
}

#[test]
fn an_agent_is_named_like_the_app_names_it_the_first_line_of_its_prompt() {
    use dine::notify::agent_title;
    assert_eq!(
        agent_title(
            Some("\nFix the login page\nIt breaks on Safari."),
            &["web"],
            "abcd1234"
        ),
        "Fix the login page"
    );
    let long = "Rewrite the whole billing module so that invoices are generated per tenant";
    let t = agent_title(Some(long), &[], "abcd1234");
    assert!(
        t.chars().count() <= 61 && long.starts_with(t.trim_end_matches('…')),
        "{t}"
    );
    assert!(
        t.ends_with('…') && !t.trim_end_matches('…').ends_with(' '),
        "cut at a word: {t}"
    );
    assert_eq!(agent_title(None, &["api", "web"], "abcd1234"), "api + web");
    assert_eq!(agent_title(Some("  "), &[], "abcd1234"), "abcd1234");
}
