//! A machine in use that restarts on a build whose base image recipe
//! changed (a self-update) builds that base at once, so the first new
//! sandbox after the update does not wait minutes for it. A stand-in `msb`
//! (tests/fake-msb.sh) logs its calls.

use crate::common;
use common::SHELL;
use common::fake::World;
use std::time::{Duration, Instant};

fn base_checks(w: &World) -> usize {
    let want = format!("snapshot inspect {}", dine::base::BASE);
    std::fs::read_to_string(w.msb.join("calls"))
        .unwrap_or_default()
        .lines()
        .filter(|l| *l == want)
        .count()
}

#[tokio::test]
async fn a_restarted_dined_with_sandboxes_checks_for_its_base_at_once() {
    let mut w = World::start();
    let agent = w.d.new_agent(&["--agent", SHELL]);
    w.d.wait_started(&agent).await;
    let before = base_checks(&w);
    w.d.restart();
    let t = Instant::now();
    while base_checks(&w) == before {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "no base check after the restart: {}",
            w.d.log()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
