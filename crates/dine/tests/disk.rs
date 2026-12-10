//! A machine's disk running low: dined tells the owner once, naming the
//! biggest folders, `dine ls` and `dine doctor` say so, and no sandbox is
//! made or grown that would leave less than the floor. Against the
//! stand-in `msb`; the limits are set past the test machine's free space.

use crate::common;
use common::fake::World;
use dine_proto::notify::EventKind;
use dine_proto::{Request, Response};
use std::time::{Duration, Instant};

/// A world whose disk counts as low: the limit is far above any free space.
/// dined's home folder, which it also looks under for the biggest
/// folders, is `home`, an empty one of the test's, never the host's.
fn low(home: &std::path::Path) -> World {
    World::start_with(vec![
        ("DINE_DISK_LOW_MIB".into(), "1000000000".into()),
        ("DINE_DISK_EVERY_MS".into(), "200".into()),
        ("DINE_DISK_BIGGEST_MS".into(), "500".into()),
        ("HOME".into(), home.display().to_string()),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_low_disk_is_told_to_the_owner_once_naming_the_biggest_folders() {
    let home = common::TempDir::new("dine-disk-home");
    let w = low(&home);
    // Something big in dined's state folder, to be named.
    let big = w.d.home.join("data/big-cache");
    std::fs::create_dir_all(&big).unwrap();
    std::fs::write(big.join("blob"), vec![1u8; 8 << 20]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let items = loop {
        let items = match w.d.request(Request::Inbox).await {
            Response::Inbox { items } => items,
            other => panic!("{other:?}"),
        };
        let disk: Vec<_> = items
            .into_iter()
            .filter(|i| i.notice.kind == EventKind::DiskLow)
            .collect();
        if !disk.is_empty() {
            break disk;
        }
        assert!(Instant::now() < deadline, "no notice\n{}", w.d.log());
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(items[0].notice.text.contains("free of"), "{:?}", items[0]);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let n = match w.d.request(Request::Inbox).await {
        Response::Inbox { items } => items
            .iter()
            .filter(|i| i.notice.kind == EventKind::DiskLow)
            .count(),
        other => panic!("{other:?}"),
    };
    assert_eq!(n, 1, "told more than once");

    // dine ls says it, with where the space went.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let ls = String::from_utf8_lossy(&w.d.cli(&["ls"]).stdout).into_owned();
        if ls.contains("Disk is low") && ls.contains("big-cache") {
            break;
        }
        assert!(Instant::now() < deadline, "{ls}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // dine doctor fails, saying why.
    let out = w.d.run(&["doctor"], "");
    assert!(!out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("disk") && text.contains("low"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disk_with_room_is_quiet_and_dine_doctor_passes() {
    let w = World::start_with(vec![
        ("DINE_DISK_LOW_MIB".into(), "1".into()),
        ("DINE_DISK_EVERY_MS".into(), "200".into()),
    ]);
    tokio::time::sleep(Duration::from_secs(1)).await;
    let ls = String::from_utf8_lossy(&w.d.cli(&["ls"]).stdout).into_owned();
    assert!(ls.contains("Disk:") && !ls.contains("Disk is low"), "{ls}");
    let out = w.d.run(&["doctor"], "");
    assert!(out.status.success(), "{out:?}");
    match w.d.request(Request::Inbox).await {
        Response::Inbox { items } => {
            assert!(!items.iter().any(|i| i.notice.kind == EventKind::DiskLow))
        }
        other => panic!("{other:?}"),
    }
}

/// No sandbox is made that would leave less than the floor free: refused
/// at once with what is free and what dine keeps, and nothing is created.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_sandbox_is_refused_when_it_would_leave_less_than_the_floor() {
    let w = World::start_with(vec![("DINE_DISK_FLOOR_MIB".into(), "1000000000".into())]);
    w.add_credential();
    let out = w.d.run(
        &[
            "new",
            common::fake::WIDGET,
            "go",
            "--agent",
            "claude",
            "--no-attach",
        ],
        "",
    );
    assert!(!out.status.success(), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("free") && err.contains("keeps"), "{err}");
    match w.d.request(Request::List).await {
        Response::Workspaces { workspaces, .. } => assert!(workspaces.is_empty()),
        other => panic!("{other:?}"),
    }
}

/// `dine ls` shows what each sandbox takes on disk, and all of them
/// together beside the machine's free space.
#[tokio::test(flavor = "multi_thread")]
async fn dine_ls_shows_each_sandboxs_disk_use_and_the_total() {
    let w = World::start_with(vec![("DINE_DISK_EVERY_MS".into(), "200".into())]);
    w.add_credential();
    let id = w.d.new_agent(&[
        common::fake::WIDGET,
        "go",
        "--agent",
        "claude",
        "--cred",
        "anthropic",
    ]);
    w.wait_running(&id).await;
    // What msb keeps for the sandbox: its disk and logs.
    let dir = w.msb.join("sandboxes").join(id.workspace.sandbox_name());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rootfs.img"), vec![3u8; 6 << 20]).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let out = w.d.cli(&["ls", "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let used = v["workspaces"][0]["disk_used_mib"].as_u64();
        if used.is_some_and(|u| u >= 6) {
            assert!(v["disk"]["sandboxes_mib"].as_u64().unwrap() >= 6, "{v}");
            break;
        }
        assert!(Instant::now() < deadline, "{v}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let ls = String::from_utf8_lossy(&w.d.cli(&["ls"]).stdout).into_owned();
    assert!(ls.contains("DISK"), "{ls}");
    assert!(ls.contains("6 MB"), "{ls}");
    assert!(ls.contains("sandboxes take"), "{ls}");
}

/// Sandboxes still being made count against the floor: a burst of new
/// sandboxes cannot all pass on the same free space before any clones.
#[tokio::test(flavor = "multi_thread")]
async fn sandboxes_still_being_made_count_against_the_floor() {
    let free = dine::disk::space(&std::env::temp_dir()).unwrap().1;
    // Room for one new sandbox (1 GB) above the floor, not two.
    let floor = free - 1536;
    let w = World::start_with(vec![
        ("DINE_DISK_FLOOR_MIB".into(), floor.to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    w.hold("clone");
    let new = || {
        w.d.run(
            &[
                "new",
                common::fake::WIDGET,
                "go",
                "--agent",
                "claude",
                "--no-attach",
            ],
            "",
        )
    };
    let first = new();
    assert!(first.status.success(), "{first:?}");
    let second = new();
    assert!(!second.status.success(), "two passed on the same room");
    assert!(
        String::from_utf8_lossy(&second.stderr).contains("keeps"),
        "{second:?}"
    );
    w.release("clone");
}
