//! Devices sign in to a real dined over the relay by being added by the
//! owner at the machine. There is no other way in.

use crate::common;
use common::Dine;
use dine::client::Client;
use dine::net::{self, CLIENT_ALPN};
use dine_proto::{MachineInfo, Request, Response};
use iroh::SecretKey;
use iroh::endpoint::Connection;

async fn request(conn: &Connection, req: Request) -> anyhow::Result<Response> {
    Client::from_stream(net::open_stream(conn).await?)
        .request(&req)
        .await
}

async fn can_list(key: &SecretKey, m: &MachineInfo) -> bool {
    let ep = net::client_endpoint(key.clone()).await.unwrap();
    let Ok(conn) = net::connect(&ep, m, CLIENT_ALPN).await else {
        return false;
    };
    matches!(
        request(&conn, Request::List).await,
        Ok(Response::Workspaces { .. })
    )
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn an_added_device_attaches_over_the_relay_and_is_cut_off_when_removed() {
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", "sh -c 'echo remote-ready; cat'"]);
    let m = d.machine().await;
    let phone = SecretKey::generate();
    assert!(!can_list(&phone, &m).await, "a stranger is refused");
    d.add_device(&phone, "phone");

    let ep = net::client_endpoint(phone.clone()).await.unwrap();
    let conn = net::connect(&ep, &m, CLIENT_ALPN).await.unwrap();
    match request(&conn, Request::List).await.unwrap() {
        Response::Workspaces { workspaces, .. } => {
            assert!(workspaces.iter().any(|w| w.id == agent.workspace))
        }
        other => panic!("{other:?}"),
    }

    d.wait_started(&agent).await;
    let stream = net::open_stream(&conn).await.unwrap();
    let mut t = Client::from_stream(stream)
        .attach(&agent, true, 80, 24)
        .await
        .unwrap();
    let mut screen = String::new();
    while !screen.contains("remote-ready") {
        screen.push_str(&String::from_utf8_lossy(
            &t.next_output().await.unwrap().unwrap(),
        ));
    }
    t.send_input(b"over-iroh\r").await.unwrap();
    while !screen.contains("over-iroh\r\nover-iroh") {
        screen.push_str(&String::from_utf8_lossy(
            &t.next_output().await.unwrap().unwrap(),
        ));
    }

    d.cli(&["revoke", &phone.public().to_string()]);
    assert!(
        request(&conn, Request::List).await.is_err(),
        "the open connection is closed on revoke"
    );
    assert!(!can_list(&phone, &m).await, "a removed device is cut off");
}

#[tokio::test]
#[ignore = "talks to a real dined over the relay: run scripts/e2e.sh"]
async fn the_old_google_sign_in_channel_is_gone() {
    let d = Dine::start();
    let m = d.machine().await;
    let phone = SecretKey::generate();
    let ep = net::client_endpoint(phone.clone()).await.unwrap();
    assert!(
        net::connect(&ep, &m, b"dine/login/1").await.is_err(),
        "the machine no longer accepts the sign-in ALPN"
    );
    assert!(!can_list(&phone, &m).await, "a stranger is refused");
}
