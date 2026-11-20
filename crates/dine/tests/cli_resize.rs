//! `dine set` against a stand-in dined: it shows the plan before applying,
//! and says what to do when dined is too old to resize.

use dine::wire::{read_frame, write_frame};
use dine_proto::{Capacity, Request, ResizeHow, ResizePlan, Resources, Response};
use std::path::PathBuf;
use std::process::Output;
use std::sync::{Arc, Mutex};
use tokio::net::UnixListener;

const BIN: &str = env!("CARGO_BIN_EXE_dine");

fn plan(how: ResizeHow) -> ResizePlan {
    let current = Resources {
        cpus: 2,
        memory_mib: 2048,
        disk_mib: Some(4096),
    };
    ResizePlan {
        current,
        target: Resources { cpus: 4, ..current },
        how,
        why: (how == ResizeHow::Restart).then(|| "It booted with room for 2 CPUs and 2 GB.".into()),
        refused: None,
        warnings: vec![],
        capacity: Capacity {
            cpus: 12,
            memory_mib: 16384,
            memory_free_mib: 9000,
            memory_limit_mib: 16384,
            cpus_limit: 12,
            disk_free_mib: 20480,
            disk_floor_mib: 0,
            others: 2,
            others_cpus: 4,
            others_memory_mib: 6144,
        },
        min: Resources {
            cpus: 1,
            memory_mib: 1024,
            disk_mib: Some(4096),
        },
        max: Resources {
            cpus: 12,
            memory_mib: 10240,
            disk_mib: Some(24576),
        },
        memory_used_mib: Some(700),
        live_max: None,
    }
}

/// A dined that answers every request with `answer`, or closes the stream
/// unanswered like a dined from before resizing. Records what it was asked.
fn fake_dined(answer: Option<Response>) -> (PathBuf, Arc<Mutex<Vec<Request>>>) {
    let home =
        std::env::temp_dir().join(format!("dine-cli-resize-{}-{}", std::process::id(), rand()));
    std::fs::create_dir_all(&home).unwrap();
    let listener = UnixListener::bind(home.join("dined.sock")).unwrap();
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let Ok(req) = read_frame::<Request>(&mut s).await else {
                continue;
            };
            log.lock().unwrap().push(req);
            if let Some(a) = &answer {
                let _ = write_frame(&mut s, a).await;
            }
        }
    });
    (home, seen)
}

fn rand() -> u64 {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).unwrap();
    u64::from_le_bytes(b)
}

async fn dine(home: &PathBuf, args: &[&str]) -> Output {
    let mut c = tokio::process::Command::new(BIN);
    c.args(args).env("DINE_HOME", home);
    c.output().await.unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[tokio::test]
async fn a_dry_run_shows_the_plan_and_the_room_and_changes_nothing() {
    let (home, seen) = fake_dined(Some(Response::ResizePlan {
        plan: plan(ResizeHow::Restart),
    }));
    let out = dine(&home, &["set", "abcd1234", "--cpus", "4", "--dry-run"]).await;
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("2 -> 4"), "{t}");
    assert!(t.contains("Restarts the sandbox"), "{t}");
    assert!(t.contains("booted with room for 2 CPUs"), "{t}");
    assert!(t.contains("12 CPUs"), "the machine's room: {t}");
    assert!(t.contains("2 other sandboxes hold 4 CPUs and 6 GB"), "{t}");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "only the plan was asked for: {seen:?}");
    assert!(matches!(seen[0], Request::ResizePlan { .. }));
}

#[tokio::test]
async fn a_live_resize_says_the_agents_kept_running() {
    let (home, seen) = fake_dined(Some(Response::ResizePlan {
        plan: plan(ResizeHow::Live),
    }));
    let out = dine(&home, &["set", "abcd1234", "--cpus", "4", "--disk", "8G"]).await;
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(t.contains("Applies live"), "{t}");
    let seen = seen.lock().unwrap();
    let Some(Request::Resize { resize, .. }) = seen.get(1) else {
        panic!("applied after the plan: {seen:?}");
    };
    assert_eq!((resize.cpus, resize.disk_mib), (Some(4), Some(8192)));
}

#[tokio::test]
async fn a_refused_resize_fails_with_the_reason() {
    let mut p = plan(ResizeHow::Live);
    p.refused = Some("lab has 12 CPUs; pick 1 to 12.".into());
    let (home, seen) = fake_dined(Some(Response::ResizePlan { plan: p }));
    let out = dine(&home, &["set", "abcd1234", "--cpus", "40"]).await;
    assert!(!out.status.success());
    assert!(text(&out).contains("lab has 12 CPUs"), "{}", text(&out));
    assert_eq!(seen.lock().unwrap().len(), 1, "nothing was applied");
}

#[tokio::test]
async fn an_older_dined_gets_a_way_forward_not_a_hang() {
    let (home, _) = fake_dined(None);
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        dine(&home, &["set", "abcd1234", "--memory", "4G"]),
    )
    .await
    .expect("no hang");
    let t = text(&out);
    assert!(!out.status.success());
    assert!(t.contains("older"), "{t}");
    assert!(t.contains("restart dined"), "{t}");
}
