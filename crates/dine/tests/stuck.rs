//! dined notices its own runtime is stuck: every worker blocked, so no task
//! runs and nothing is logged.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

fn runtime(workers: usize) -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn a_runtime_whose_workers_all_block_is_reported() {
    let rt = runtime(2);
    let (tx, rx) = mpsc::channel();
    dine::stuck::watch(
        rt.handle().clone(),
        Duration::from_millis(50),
        Duration::from_millis(300),
        move |report| {
            let _ = tx.send(report);
        },
    );
    // Both workers wait on a lock nobody releases, as in a deadlock.
    let held = Arc::new(Mutex::new(()));
    let guard = held.lock().unwrap();
    for _ in 0..2 {
        let held = held.clone();
        rt.spawn(async move {
            drop(held.lock().unwrap());
        });
    }
    let report = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a stuck runtime is reported");
    assert!(report.contains("a deadlock or a blocking call"), "{report}");
    // Every thread of the process is named with its state.
    assert!(report.contains("tokio-rt-worker"), "{report}");
    drop(guard);
}

#[test]
fn a_healthy_runtime_is_never_reported() {
    let rt = runtime(2);
    let (tx, rx) = mpsc::channel();
    dine::stuck::watch(
        rt.handle().clone(),
        Duration::from_millis(20),
        Duration::from_millis(200),
        move |report| {
            let _ = tx.send(report);
        },
    );
    // Busy but answering: tasks that yield keep the runtime responsive.
    for _ in 0..4 {
        rt.spawn(async {
            loop {
                tokio::task::yield_now().await;
            }
        });
    }
    assert!(rx.recv_timeout(Duration::from_secs(1)).is_err());
}

#[test]
fn one_worker_blocked_while_others_still_answer_is_reported() {
    // As in a self-deadlock on one lock: one worker waits forever, the
    // rest serve on, until every request that needs the lock joins it.
    let rt = runtime(2);
    let (tx, rx) = mpsc::channel();
    dine::stuck::watch(
        rt.handle().clone(),
        Duration::from_millis(50),
        Duration::from_millis(400),
        move |report| {
            let _ = tx.send(report);
        },
    );
    let held = Arc::new(Mutex::new(()));
    let guard = held.lock().unwrap();
    let blocked = held.clone();
    rt.spawn(async move {
        drop(blocked.lock().unwrap());
    });
    let report = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a blocked worker is reported");
    assert!(report.contains("worker"), "{report}");
    assert!(report.contains("one task"), "{report}");
    drop(guard);
}
