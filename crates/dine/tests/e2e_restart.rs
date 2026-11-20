//! dined restarts on every deploy and can be killed for memory. Devices and
//! the LAN gateway reach it over iroh, and must learn at once that it went,
//! so they reconnect to the new dined instead of waiting on a dead link.

use crate::common;
use common::Dine;
use dine::client::Client;
use dine::net::{self, CLIENT_ALPN};
use dine_proto::{Request, Response};
use iroh::Endpoint;
use iroh::SecretKey;
use iroh::endpoint::Connection;
use rustix::process::Signal;
use std::time::{Duration, Instant};

/// A device added to `d`, connected to it, with one request answered. The
/// endpoint is returned too: dropping it would close the connection here.
async fn connected_device(d: &Dine) -> (Endpoint, Connection) {
    let key = SecretKey::generate();
    d.add_device(&key, "phone");
    let ep = net::client_endpoint(key).await.unwrap();
    let conn = net::connect(&ep, &d.machine().await, CLIENT_ALPN)
        .await
        .unwrap();
    let s = net::open_stream(&conn).await.unwrap();
    let r = Client::from_stream(s)
        .request(&Request::List)
        .await
        .unwrap();
    assert!(matches!(r, Response::Workspaces { .. }), "{r:?}");
    (ep, conn)
}

/// How long after `stop` the device's connection reads as closed.
async fn noticed_within(conn: &Connection, stop: impl FnOnce()) -> Duration {
    let at = Instant::now();
    stop();
    let _ = tokio::time::timeout(Duration::from_secs(60), conn.closed()).await;
    at.elapsed()
}

#[tokio::test]
#[ignore = "needs a relay: run scripts/e2e.sh"]
async fn a_stopped_dined_closes_its_connections_so_devices_reconnect_at_once() {
    let mut d = Dine::start();
    let (_ep, conn) = connected_device(&d).await;
    let mut exit = None;
    let took = noticed_within(&conn, || exit = Some(d.signal(Signal::TERM))).await;
    assert!(exit.unwrap().success(), "dined exits cleanly on SIGTERM");
    assert!(
        took < Duration::from_secs(5),
        "the device learned only after {took:?}"
    );
}

#[tokio::test]
#[ignore = "needs a relay: run scripts/e2e.sh"]
async fn a_killed_dined_is_noticed_well_before_the_default_idle_timeout() {
    let mut d = Dine::start();
    let (_ep, conn) = connected_device(&d).await;
    let took = noticed_within(&conn, || {
        d.signal(Signal::KILL);
    })
    .await;
    assert!(
        took < Duration::from_secs(12),
        "the device learned only after {took:?}"
    );
}
