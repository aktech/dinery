//! Files dropped into the app: the names they get in the sandbox, and the
//! prompt that points the agent at them.

use dine_proto::files::{UPLOAD_DIR, safe_name, upload_paths, with_files};

#[test]
fn a_name_keeps_only_its_last_part_so_it_never_leaves_the_upload_folder() {
    assert_eq!(safe_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_name("/etc/shadow"), "shadow");
    assert_eq!(safe_name(r"C:\Users\alice\pic.png"), "pic.png");
    assert_eq!(safe_name("a/.."), "file");
    for bad in ["", ".", "..", "...", "///", "\\", "\0", "\n"] {
        assert_eq!(safe_name(bad), "file", "{bad:?}");
    }
}

#[test]
fn a_name_is_plain_ascii_with_no_spaces_quotes_or_hidden_dot() {
    assert_eq!(safe_name("my photo (1).PNG"), "my-photo-1.PNG");
    assert_eq!(safe_name(".bashrc"), "bashrc");
    assert_eq!(safe_name("-rf"), "rf");
    assert_eq!(safe_name("café.png"), "caf.png");
    assert_eq!(safe_name("a\nb\0c$(x)`y`.txt"), "a-b-c-x-y.txt");
    assert_eq!(safe_name("report.tar.gz"), "report.tar.gz");
    assert_eq!(safe_name("notes."), "notes");
    // An extension that is not plain letters and digits is part of the name.
    assert_eq!(safe_name("x.$(rm -rf)"), "x.-rm-rf");
}

#[test]
fn a_long_name_is_cut_but_keeps_its_extension() {
    let long = format!("{}.jpeg", "a".repeat(500));
    let s = safe_name(&long);
    assert!(s.len() <= 100, "{}", s.len());
    assert!(s.ends_with("a.jpeg"), "{s}");
}

#[test]
fn paths_sit_in_the_upload_folder_stamped_with_the_time_and_never_repeat() {
    let p = upload_paths(
        &["shot.png", "../shot.png", "notes.md", "shot.png"],
        1700000000123,
    );
    assert_eq!(
        p,
        [
            format!("{UPLOAD_DIR}/1700000000123-shot.png"),
            format!("{UPLOAD_DIR}/1700000000123-shot-2.png"),
            format!("{UPLOAD_DIR}/1700000000123-notes.md"),
            format!("{UPLOAD_DIR}/1700000000123-shot-3.png"),
        ]
    );
    assert_eq!(UPLOAD_DIR, "/workspace/.dine/uploads");
}

#[test]
fn the_prompt_lists_the_files_after_what_was_written() {
    let paths = vec![
        "/workspace/.dine/uploads/1-a.png".to_owned(),
        "/workspace/.dine/uploads/1-b.md".to_owned(),
    ];
    assert_eq!(
        with_files(Some("Fix the layout"), &paths),
        Some("Fix the layout\n\nAttached files:\n/workspace/.dine/uploads/1-a.png\n/workspace/.dine/uploads/1-b.md".to_owned())
    );
    assert_eq!(
        with_files(None, &paths[..1]),
        Some("Attached files:\n/workspace/.dine/uploads/1-a.png".to_owned())
    );
    assert_eq!(
        with_files(Some("  "), &paths[..1]),
        Some("Attached files:\n/workspace/.dine/uploads/1-a.png".to_owned())
    );
    assert_eq!(with_files(Some("x"), &[]), Some("x".to_owned()));
    assert_eq!(with_files(None, &[]), None);
}
