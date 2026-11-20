//! The cleanup every activity line goes through, in the guest and again in
//! dined, which trusts nothing the guest says.

use dine_proto::activity::{MAX_CHARS, clean};

#[test]
fn text_is_kept_with_whitespace_collapsed() {
    assert_eq!(
        clean("  Compiling   worker v0.3.1\t(/workspace)  ").as_deref(),
        Some("Compiling worker v0.3.1 (/workspace)")
    );
}

#[test]
fn control_characters_never_survive() {
    let s = clean("ok\x1b[31m red\x07 \u{9b}2J done\u{7f}").unwrap();
    assert!(!s.chars().any(char::is_control), "{s:?}");
    assert!(s.starts_with("ok") && s.ends_with("done"), "{s:?}");
}

#[test]
fn empty_box_drawing_and_spinner_only_lines_are_skipped() {
    for line in [
        "",
        "   ",
        "╭──────╮",
        "│ >    │",
        "────",
        "⠋",
        "✻",
        "|",
        "-",
        "▁▂▃",
        "> ",
    ] {
        assert_eq!(clean(line), None, "{line:?}");
    }
}

#[test]
fn box_borders_and_spinner_glyphs_are_dropped_around_text() {
    assert_eq!(
        clean("│ ❯ 1. Yes, run it on staging      │").as_deref(),
        Some("❯ 1. Yes, run it on staging")
    );
    assert_eq!(clean("⠙ Building index").as_deref(), Some("Building index"));
}

#[test]
fn a_spinner_in_front_goes_but_a_dot_between_words_stays() {
    for frame in ["✻", "✶", "✳", "·", "*"] {
        assert_eq!(
            clean(&format!("{frame} Thinking… (5s · esc to interrupt)")).as_deref(),
            Some("Thinking… (5s · esc to interrupt)")
        );
    }
}

#[test]
fn long_lines_are_cut_on_a_character_boundary() {
    let long = "é".repeat(500);
    let s = clean(&long).unwrap();
    assert_eq!(s.chars().count(), MAX_CHARS);
    assert!(s.ends_with('…'));
    let exact = "a".repeat(MAX_CHARS);
    assert_eq!(clean(&exact).as_deref(), Some(exact.as_str()));
}

#[test]
fn cleaning_twice_changes_nothing() {
    let long = "x y ".repeat(100);
    for line in ["⠙ Building   index", "│ ❯ 1. Yes │", long.as_str()] {
        let once = clean(line).unwrap();
        assert_eq!(clean(&once).as_deref(), Some(once.as_str()));
    }
}
