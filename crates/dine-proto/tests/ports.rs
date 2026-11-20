use dine_proto::WorkspaceInfo;
use dine_proto::ports::{MAX_TITLE_CHARS, PortInfo, PortKind, clean_title};

#[test]
fn a_title_is_collapsed_to_one_line_without_control_characters() {
    assert_eq!(
        clean_title("  Checkout\n\t preview\u{7}\u{1b}[31m  ").as_deref(),
        Some("Checkout preview[31m")
    );
}

#[test]
fn direction_overrides_and_invisible_characters_are_dropped() {
    assert_eq!(
        clean_title("safe\u{202e}txt.exe\u{200b}\u{feff}").as_deref(),
        Some("safetxt.exe")
    );
}

#[test]
fn a_blank_title_is_no_title() {
    assert_eq!(clean_title(" \n\u{0}\u{200b} "), None);
}

#[test]
fn a_long_title_is_cut_with_an_ellipsis() {
    let t = clean_title(&"é".repeat(500)).unwrap();
    assert_eq!(t.chars().count(), MAX_TITLE_CHARS);
    assert!(t.ends_with('…'));
}

#[test]
fn port_info_reads_and_tolerates_a_kind_it_does_not_know() {
    let p: Vec<PortInfo> = serde_json::from_str(
        r#"[{"port":8000,"title":"Shop","kind":"http"},{"port":7000,"title":null,"kind":"grpc"}]"#,
    )
    .unwrap();
    assert_eq!(p[0].kind, PortKind::Http);
    assert_eq!(p[0].title.as_deref(), Some("Shop"));
    assert_eq!(p[1].kind, PortKind::Other);
}

#[test]
fn a_workspace_from_an_older_machine_has_no_port_info() {
    let w: WorkspaceInfo = serde_json::from_str(
        r#"{"id":"abcdefgh","name":"n","state":"running","detail":null,"projects":[],"agents":[],"ports":[8000]}"#,
    )
    .unwrap();
    assert_eq!(w.ports, vec![8000]);
    assert!(w.port_info.is_empty());
}
