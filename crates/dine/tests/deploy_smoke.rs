//! The deploy gate's last check (docs/deploy.md#the-deploy-gate): the new
//! dined must still make a sandbox and clone into it. A build that breaks
//! every `dine new` (a clone that cannot resolve github.com) is put back.

use crate::common;
use common::fake::World;
use dine_proto::{Request, Response};

async fn sandboxes(w: &World) -> usize {
    match w.d.request(Request::List).await {
        Response::Workspaces { workspaces, .. } => workspaces.len(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_build_that_cannot_make_a_sandbox_fails_the_gate_and_one_that_can_passes() {
    let w = World::start();
    let socket = w.d.home.join("dined.sock");
    let ok = dine::update::gate::fresh_sandbox(&socket).await;
    assert_eq!(ok, Ok(None), "a sandbox is made and cloned into");
    assert_eq!(sandboxes(&w).await, 0, "and removed again");

    std::fs::write(
        w.msb.join("fail-clone"),
        "fatal: unable to access 'https://github.com/octocat/Hello-World/': Could not resolve host: github.com\n",
    )
    .unwrap();
    let broken = dine::update::gate::fresh_sandbox(&socket).await;
    let why = broken.expect_err("a clone that fails fails the gate");
    assert!(why.contains("Could not resolve host"), "{why}");
    assert_eq!(sandboxes(&w).await, 0, "the failed one is removed too");
}
