//! What a guest reports about its ports is checked before any client sees
//! it: the title is text a page in the sandbox chose.

use dine::model::ports_from_guest;
use dine_proto::ports::{MAX_TITLE_CHARS, PortKind};

#[test]
fn each_port_is_listed_with_what_it_serves() {
    let (ports, info) = ports_from_guest(
        r#"[{"port":8000,"title":"Checkout preview","kind":"http"},{"port":7000,"title":null,"kind":"other"}]"#,
    );
    assert_eq!(ports, vec![7000, 8000]);
    assert_eq!(info[0].port, 7000);
    assert_eq!(info[0].kind, PortKind::Other);
    assert_eq!(info[1].title.as_deref(), Some("Checkout preview"));
    assert_eq!(info[1].kind, PortKind::Http);
}

#[test]
fn a_title_is_cleaned_again_whatever_the_guest_sent() {
    let raw = format!(
        r#"[{{"port":8000,"title":"a\u001b[2J\nb\u202e{}","kind":"http"}},{{"port":3000,"title":" \u0007 ","kind":"http"}}]"#,
        "x".repeat(100_000)
    );
    let (_, info) = ports_from_guest(&raw);
    let t = info[1].title.as_deref().unwrap();
    assert!(t.starts_with("a[2J bx"), "{t}");
    assert_eq!(t.chars().count(), MAX_TITLE_CHARS);
    assert_eq!(info[0].title, None);
}

#[test]
fn a_flood_of_ports_or_repeats_is_cut_down() {
    let entries: Vec<String> = (0..500u16)
        .map(|i| format!(r#"{{"port":{},"title":"t","kind":"http"}}"#, 1000 + i % 300))
        .collect();
    let (ports, info) = ports_from_guest(&format!("[{}]", entries.join(",")));
    assert_eq!(ports.len(), 64);
    assert_eq!(info.len(), 64);
    assert!(ports.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn an_older_guest_listing_bare_ports_still_lists_them() {
    let (ports, info) = ports_from_guest("[8000, 3000]\n");
    assert_eq!(ports, vec![3000, 8000]);
    assert!(info.is_empty());
}

#[test]
fn garbage_lists_nothing() {
    for junk in ["", "null", "{}", "[{\"port\":\"x\"}]", "\u{0}\u{ff}"] {
        assert_eq!(ports_from_guest(junk), (vec![], vec![]), "{junk:?}");
    }
}

#[test]
fn branches_the_guest_reports_are_cleaned_and_limited() {
    use dine::model::branches_from_guest;
    let b = branches_from_guest(r#"{"api":"main","web":"fe\u001b[2Jat\nure","big":"x"}"#);
    assert_eq!(b["api"], "main");
    assert_eq!(b["web"], "fe[2Jature");
    assert_eq!(b["big"], "x");
    let long = format!(r#"{{"api":"{}"}}"#, "y".repeat(10_000));
    assert!(branches_from_guest(&long)["api"].chars().count() <= 256);
    assert!(branches_from_guest("not json").is_empty());
    let many: String = (0..200)
        .map(|i| format!(r#""p{i}":"main""#))
        .collect::<Vec<_>>()
        .join(",");
    assert!(branches_from_guest(&format!("{{{many}}}")).len() <= 64);
}
