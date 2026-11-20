//! Messages agents send their owner with `dine notify`: what is accepted,
//! how often, and who receives them on which channel.

use dine::notify::message::{
    Asked, Gate, MAX_TEXT, MAX_TITLE, PER_HOUR, body_of_answer, deliveries, run_result,
};
use dine_proto::notify::{Channel, EventKind, Notify, OWNER, Prefs, Security, Smtp};
use dine_proto::profile::Role;
use dine_proto::schedule::RunStatus;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn users() -> BTreeMap<String, Role> {
    [
        ("alice@example.com".to_owned(), Role::Owner),
        ("bob@example.com".to_owned(), Role::Member),
    ]
    .into()
}

fn mail_on() -> Notify {
    Notify {
        smtp: Some(Smtp {
            host: "smtp.example.com".into(),
            port: 587,
            security: Security::StartTls,
            username: "dine@example.com".into(),
            from: "dine@example.com".into(),
            machine: "m-1".into(),
        }),
        ..Default::default()
    }
}

#[test]
fn a_message_too_long_empty_or_with_a_long_title_is_refused() {
    let mut g = Gate::default();
    let t = Instant::now();
    let long = "a".repeat(MAX_TEXT + 1);
    assert!(
        g.admit("w1", None, &long, t)
            .unwrap_err()
            .contains("at most")
    );
    assert!(g.admit("w1", None, "  \n ", t).is_err());
    let title = "t".repeat(MAX_TITLE + 1);
    assert!(g.admit("w1", Some(&title), "done", t).is_err());
    // Refusals do not count against the sandbox's allowance.
    for _ in 0..PER_HOUR {
        g.admit("w1", None, "done", t).unwrap();
    }
}

#[test]
fn control_characters_are_dropped_but_lines_and_markdown_kept() {
    let mut g = Gate::default();
    let m = g
        .admit(
            "w1",
            Some("Deploy\u{1b}[31m done"),
            "# Result\n\n- ok\u{7}\tall green",
            Instant::now(),
        )
        .unwrap();
    assert_eq!(m.title.as_deref(), Some("Deploy[31m done"));
    assert_eq!(m.text, "# Result\n\n- ok\tall green");
}

#[test]
fn each_sandbox_may_send_a_few_an_hour_and_one_sandbox_cannot_use_up_anothers() {
    let mut g = Gate::default();
    let t = Instant::now();
    for _ in 0..PER_HOUR {
        g.admit("w1", None, "step done", t).unwrap();
    }
    let e = g.admit("w1", None, "one more", t).unwrap_err();
    assert!(e.contains("an hour"), "{e}");
    g.admit("w2", None, "mine", t).unwrap();
    g.admit("w1", None, "later", t + Duration::from_secs(3600))
        .unwrap();
}

#[test]
fn a_message_goes_to_the_sandboxs_owner_only() {
    let n = mail_on();
    let all = Asked::default();
    let ds = deliveries(Some("bob@example.com"), all, &users(), &n);
    assert!(ds.iter().all(|d| d.subject == "bob@example.com"), "{ds:?}");
    let mail: Vec<_> = ds.iter().filter_map(|d| d.address.as_deref()).collect();
    assert_eq!(mail, ["bob@example.com"]);
    // A sandbox started from a device belongs to the owners.
    let ds = deliveries(None, all, &users(), &n);
    assert!(
        ds.iter()
            .all(|d| d.subject == "alice@example.com" || d.subject == OWNER)
    );
    assert!(ds.iter().any(|d| d.subject == "alice@example.com"));
    // Someone taken off the list hears nothing from what they started.
    assert!(deliveries(Some("dave@example.com"), all, &users(), &n).is_empty());
}

#[test]
fn email_or_push_alone_sends_on_that_one_and_the_bell_within_the_owners_settings() {
    let mut n = mail_on();
    let channels = |a: Asked, n: &Notify| -> Vec<Channel> {
        deliveries(Some("bob@example.com"), a, &users(), n)
            .iter()
            .map(|d| d.channel)
            .collect()
    };
    let email = Asked {
        email: true,
        push: false,
    };
    assert_eq!(
        channels(Asked::default(), &n),
        [Channel::Email, Channel::InApp, Channel::Push]
    );
    assert_eq!(channels(email, &n), [Channel::Email, Channel::InApp]);
    assert_eq!(
        channels(
            Asked {
                email: false,
                push: true
            },
            &n
        ),
        [Channel::InApp, Channel::Push]
    );
    // The owner turned email off for messages: the agent cannot turn it on.
    n.people.insert(
        "bob@example.com".into(),
        Prefs::default().with(EventKind::Message, Channel::Email, false),
    );
    assert_eq!(channels(email, &n), [Channel::InApp]);
}

#[test]
fn a_long_answer_is_cut_to_the_cap_with_a_pointer_to_the_run() {
    let short = "Three emails need you.";
    assert_eq!(body_of_answer(short), short);
    let long = "é".repeat(MAX_TEXT);
    let body = body_of_answer(&long);
    assert!(body.len() <= MAX_TEXT, "{}", body.len());
    assert!(body.ends_with("The rest is on the run's page."), "{body}");
}

#[test]
fn a_workflow_that_reports_sends_its_answer_as_a_message_and_failures_stay_platform_events() {
    assert_eq!(
        run_result(RunStatus::Succeeded, true),
        Some(EventKind::Message)
    );
    assert_eq!(
        run_result(RunStatus::Succeeded, false),
        Some(EventKind::RunFinished)
    );
    assert_eq!(
        run_result(RunStatus::Failed, true),
        Some(EventKind::RunFailed)
    );
    assert_eq!(
        run_result(RunStatus::TimedOut, true),
        Some(EventKind::RunFailed)
    );
    assert_eq!(run_result(RunStatus::Skipped, true), None);
}

#[test]
fn the_reply_says_per_channel_what_happened_to_the_message() {
    use dine::notify::message::report;
    use dine::notify::outbox::State;
    let sent = State::Sent { at_ms: 1 };
    let refused = State::GaveUp {
        at_ms: 1,
        why: "the server answered 550: no such user".into(),
    };
    let lines = report(
        &[
            (Channel::InApp, &sent, 1),
            (Channel::Email, &sent, 1),
            (Channel::Push, &refused, 1),
        ],
        true,
        Asked::default(),
    );
    assert_eq!(
        lines,
        [
            "email: sent",
            "in app: in the bell",
            "push: not sent: the server answered 550: no such user"
        ]
    );
    // Waiting for the digest, handed to the machine that sends, and a
    // channel the owner's settings leave out.
    let lines = report(
        &[
            (Channel::Email, &State::Pending, 0),
            (Channel::InApp, &sent, 1),
        ],
        false,
        Asked::default(),
    );
    assert_eq!(
        lines,
        [
            "email: waiting: it joins the next digest, within a minute",
            "in app: in the bell",
            "push: not sent: off in the owner's settings"
        ]
    );
    let relayed = report(&[(Channel::Email, &sent, 1)], false, Asked::default());
    assert_eq!(relayed[0], "email: handed to the machine that sends email");
    // `--email` alone: push was not asked for, which is not the owner's doing.
    let only_email = Asked {
        email: true,
        push: false,
    };
    let lines = report(&[(Channel::Email, &sent, 1)], true, only_email);
    assert_eq!(lines[2], "push: not asked for");
}
