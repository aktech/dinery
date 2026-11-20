//! A dined restart (every deploy restarts it) under a web terminal. The
//! terminal session lives in the sandbox, and the listening sockets outlive
//! dined (systemd socket activation), so the app's next try to attach
//! waits for the new dined instead of failing, and gets everything the
//! session printed.

use crate::common;
use common::fake::World;
use common::ws::WebTerm;
use std::io::Write;
use std::time::{Duration, Instant};

#[tokio::test]
async fn a_web_terminal_reattaches_on_its_first_try_across_a_restart_and_loses_no_output() {
    let mut w = World::start_activated();
    w.add_credential();
    let id = w.new_held_at("clone");
    w.release("clone");
    w.assert_up(&id).await;
    let out = w.guest(&id).join("run/sessions").join(format!("{id}.out"));
    let print = |s: &str| {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&out)
            .unwrap();
        f.write_all(s.as_bytes()).unwrap();
    };
    print("before the restart\n");
    let addr = w.d.lan_addr();
    let mut t = within(WebTerm::attach(addr, &id)).await.unwrap();
    assert!(t.until("before the restart", Duration::from_secs(10)).await);

    // systemd stops dined: the terminal's stream ends, the agent prints on.
    let stop = Instant::now();
    w.d.signal(rustix::process::Signal::TERM);
    t.ended(Duration::from_secs(5)).await;
    print("while dined was down\n");
    // The app tries again at once, before the next dined is up.
    let again = tokio::spawn(async move { WebTerm::attach(addr, &id).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = Instant::now();
    w.d.come_back();
    let mut t = within(again)
        .await
        .unwrap()
        .unwrap_or_else(|e| panic!("the first try after the restart failed: {e}\n{}", w.d.log()));
    assert!(
        t.until("while dined was down", Duration::from_secs(10))
            .await
    );
    assert!(t.screen.contains("before the restart"), "{:?}", t.screen);
    let took = started.elapsed();
    assert!(
        took < Duration::from_secs(1),
        "re-attached {took:?} after dined started"
    );
    // The app says nothing about a drop shorter than 3 s (web/src/link-state.ts
    // QUIET_MS): the whole restart, stop to output, must fit in it.
    let whole = stop.elapsed();
    assert!(
        whole < Duration::from_secs(3),
        "the restart showed after {whole:?}"
    );
}

async fn within<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(10), f)
        .await
        .expect("no answer within 10 s")
}
