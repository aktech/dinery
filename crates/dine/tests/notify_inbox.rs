//! The bell: each person's notices on one machine.

use dine::notify::inbox::{Inbox, MAX_ITEMS};
use dine_proto::notify::{EventKind, Notice};

fn notice(id: &str, at_ms: u64) -> Notice {
    Notice {
        id: id.into(),
        kind: EventKind::NeedsInput,
        at_ms,
        machine: "m".into(),
        title: "t".into(),
        text: String::new(),
        link: "/".into(),
        untrusted: false,
    }
}

fn path(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dine-inbox-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.join("inbox.json")
}

#[test]
fn each_person_sees_only_their_notices_newest_first_and_each_once() {
    let p = path("own");
    let mut i = Inbox::open(&p);
    i.add("alice@example.com", notice("a", 1)).unwrap();
    i.add("alice@example.com", notice("b", 2)).unwrap();
    i.add("alice@example.com", notice("a", 1)).unwrap();
    i.add("bob@example.com", notice("c", 3)).unwrap();
    let alice: Vec<String> = Inbox::open(&p)
        .items("alice@example.com")
        .into_iter()
        .map(|x| x.notice.id)
        .collect();
    assert_eq!(alice, ["b", "a"]);
}

#[test]
fn reading_marks_one_or_all_and_lasts() {
    let p = path("read");
    let mut i = Inbox::open(&p);
    for n in ["a", "b", "c"] {
        i.add("alice@example.com", notice(n, 1)).unwrap();
    }
    i.add("bob@example.com", notice("x", 1)).unwrap();
    i.read("alice@example.com", &["b".to_owned()]).unwrap();
    let unread = |i: &Inbox, who| i.items(who).iter().filter(|x| !x.read).count();
    assert_eq!(unread(&Inbox::open(&p), "alice@example.com"), 2);
    i.read("alice@example.com", &[]).unwrap();
    let i = Inbox::open(&p);
    assert_eq!(unread(&i, "alice@example.com"), 0);
    assert_eq!(
        unread(&i, "bob@example.com"),
        1,
        "another person's stay unread"
    );
}

#[test]
fn only_the_newest_are_kept() {
    let mut i = Inbox::open(&path("cap"));
    for n in 0..(MAX_ITEMS as u64 + 10) {
        i.add("alice@example.com", notice(&n.to_string(), n))
            .unwrap();
    }
    let items = i.items("alice@example.com");
    assert_eq!(items.len(), MAX_ITEMS);
    assert_eq!(items[0].notice.id, (MAX_ITEMS as u64 + 9).to_string());
}
