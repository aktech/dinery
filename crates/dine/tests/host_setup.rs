//! `dine machine set --control-plane` prepares the host itself: the
//! database key (0600, outside the data directory) and the systemd drop-in
//! that hands it to dined with LoadCredential. `dine machine check` says
//! what is missing.

use dine::host::{Host, check_control_plane, prepare_control_plane};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn host(tag: &str) -> (Host, PathBuf) {
    let root = std::env::temp_dir().join(format!("dine-host-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data")).unwrap();
    let systemctl = root.join("systemctl.sh");
    std::fs::write(
        &systemctl,
        format!(
            "#!/bin/sh\necho \"$@\" >> {}\n",
            root.join("systemctl.calls").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&systemctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let h = Host {
        data_dir: root.join("data"),
        key_file: root.join("config/dine/db.key"),
        unit_dir: root.join("config/systemd/user"),
        systemctl: systemctl.display().to_string(),
    };
    // dined's unit, as the installer writes it.
    std::fs::create_dir_all(&h.unit_dir).unwrap();
    std::fs::write(
        h.unit_dir.join("dined.service"),
        "[Service]\nExecStart=dine daemon\n",
    )
    .unwrap();
    (h, root)
}

#[test]
fn preparing_makes_the_key_and_the_drop_in_and_reloads_systemd() {
    let (h, root) = host("prepare");
    let before = check_control_plane(&h);
    assert!(
        before.iter().any(|c| !c.ok),
        "nothing is set up yet: {before:?}"
    );

    let done = prepare_control_plane(&h).unwrap();
    assert!(!done.is_empty());
    let mode = std::fs::metadata(&h.key_file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let drop_in =
        std::fs::read_to_string(h.unit_dir.join("dined.service.d/control-plane.conf")).unwrap();
    assert!(
        drop_in.contains(&format!(
            "LoadCredential=dine-db-key:{}",
            h.key_file.display()
        )),
        "{drop_in}"
    );
    let calls = std::fs::read_to_string(root.join("systemctl.calls")).unwrap();
    assert!(calls.contains("--user daemon-reload"), "{calls}");

    let after = check_control_plane(&h);
    assert!(after.iter().all(|c| c.ok), "{after:?}");

    // Again: nothing changes, the key above all.
    let key = std::fs::read(&h.key_file).unwrap();
    prepare_control_plane(&h).unwrap();
    assert_eq!(std::fs::read(&h.key_file).unwrap(), key);
}

#[test]
fn the_check_names_a_key_others_can_read() {
    let (h, _root) = host("check");
    prepare_control_plane(&h).unwrap();
    std::fs::set_permissions(&h.key_file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let report = check_control_plane(&h);
    let bad: Vec<_> = report.iter().filter(|c| !c.ok).collect();
    assert_eq!(bad.len(), 1, "{report:?}");
    assert!(
        bad[0].fix.contains("dine machine set --control-plane"),
        "{report:?}"
    );
    // Preparing again repairs it.
    prepare_control_plane(&h).unwrap();
    assert!(check_control_plane(&h).iter().all(|c| c.ok));
}
