//! A second machine joins with dine invite and dine join. Devices added on
//! the first machine reach it without being added again.

use crate::common;
use common::Dine;
use dine::client::Client;
use dine::net::{self, CLIENT_ALPN};
use dine_proto::{MachineInfo, Request, Response};
use iroh::SecretKey;
use iroh::endpoint::Connection;
use std::time::{Duration, Instant};

async fn request(conn: &Connection, req: Request) -> anyhow::Result<Response> {
    Client::from_stream(net::open_stream(conn).await?)
        .request(&req)
        .await
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn a_joined_machine_serves_devices_added_elsewhere_until_they_are_revoked() {
    let a = Dine::start();
    let b = Dine::start();
    let token = match a.request(Request::CreateInvite).await {
        Response::Invite { token } => token,
        other => panic!("{other:?}"),
    };
    let joined = String::from_utf8(b.cli(&["join", &token]).stdout).unwrap();
    assert!(joined.contains("joined"), "{joined}");
    let on_b = b.new_agent(&["--agent", "sh -c 'echo on-machine-b; cat'"]);

    // A phone is added on machine A only.
    let ma = a.machine().await;
    let phone = SecretKey::generate();
    a.add_device(&phone, "phone");
    let ep = net::client_endpoint(phone.clone()).await.unwrap();
    let ca = net::connect(&ep, &ma, CLIENT_ALPN).await.unwrap();
    let machines: Vec<MachineInfo> = match request(&ca, Request::Fleet).await.unwrap() {
        Response::Fleet { machines, .. } => machines,
        other => panic!("{other:?}"),
    };
    assert_eq!(machines.len(), 2, "machine A lists machine B: {machines:?}");
    let mb = machines.into_iter().find(|m| m.id != ma.id).unwrap();

    // Machine B learns about the phone through fleet sync, then serves it.
    let deadline = Instant::now() + Duration::from_secs(60);
    let workspaces = loop {
        let attempt =
            async { request(&net::connect(&ep, &mb, CLIENT_ALPN).await?, Request::List).await };
        match attempt.await {
            Ok(Response::Workspaces { workspaces, .. }) => break workspaces,
            other => assert!(
                Instant::now() < deadline,
                "machine B never accepted the phone: {other:?}"
            ),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    assert!(
        workspaces.iter().any(|w| w.id == on_b.workspace),
        "the phone sees B's agents"
    );

    // A phone may not remove a machine.
    let no = request(&ca, Request::Revoke { id: mb.id.clone() })
        .await
        .unwrap();
    assert!(matches!(no, Response::Error { .. }), "{no:?}");

    // Revoked on A, refused on B.
    assert_eq!(
        a.request(Request::Revoke {
            id: phone.public().to_string()
        })
        .await,
        Response::Ok
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let attempt =
            async { request(&net::connect(&ep, &mb, CLIENT_ALPN).await?, Request::List).await };
        match attempt.await {
            Ok(Response::Workspaces { .. }) => assert!(
                Instant::now() < deadline,
                "machine B still serves a revoked phone"
            ),
            _ => break,
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    let bad = b
        .request(Request::Join {
            token: token.clone(),
        })
        .await;
    assert!(
        matches!(bad, Response::Error { .. }),
        "an invite works once: {bad:?}"
    );
}

fn fleet_names(r: Response) -> Vec<(String, String)> {
    match r {
        Response::Fleet { machines, .. } => machines.into_iter().map(|m| (m.id, m.name)).collect(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
#[ignore = "runs two dined: run scripts/e2e.sh"]
async fn a_machine_renamed_from_another_machine_is_renamed_everywhere() {
    let mut a = Dine::start();
    let b = Dine::start();
    let token = match a.request(Request::CreateInvite).await {
        Response::Invite { token } => token,
        other => panic!("{other:?}"),
    };
    b.cli(&["join", &token]);
    let a_id = a.machine().await.id;
    let b_id = b.machine().await.id;

    // The owner at B renames A: B asks A, the only key that may sign A's name.
    let out = String::from_utf8(b.cli(&["machine", "rename", &a_id, "machine-b"]).stdout).unwrap();
    assert!(out.contains("machine-b"), "{out}");
    let name_of = |names: Vec<(String, String)>, id: &str| {
        names.into_iter().find(|(k, _)| k == id).map(|(_, n)| n)
    };
    assert_eq!(
        name_of(fleet_names(a.request(Request::Fleet).await), &a_id).as_deref(),
        Some("machine-b")
    );
    assert_eq!(
        name_of(fleet_names(b.request(Request::Fleet).await), &a_id).as_deref(),
        Some("machine-b"),
        "B has the new name as soon as the command returns"
    );

    // By name, and a name another machine has is refused.
    b.cli(&["machine", "rename", "machine-b", "Paris"]);
    let taken = b
        .request(Request::RenameMachine {
            machine: b_id.clone(),
            name: "paris".into(),
        })
        .await;
    assert!(
        matches!(&taken, Response::Error { message } if message.contains("Paris")),
        "{taken:?}"
    );

    // A device renames the machine it is connected to.
    let phone = SecretKey::generate();
    a.add_device(&phone, "phone");
    let ep = net::client_endpoint(phone.clone()).await.unwrap();
    let ca = net::connect(&ep, &a.machine().await, CLIENT_ALPN)
        .await
        .unwrap();
    let r = request(
        &ca,
        Request::RenameMachine {
            machine: a_id.clone(),
            name: "Rome".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(r, Response::Ok);

    // B learns it through the usual fleet sync, and A keeps it after a restart.
    let deadline = Instant::now() + Duration::from_secs(60);
    while name_of(fleet_names(b.request(Request::Fleet).await), &a_id).as_deref() != Some("Rome") {
        assert!(Instant::now() < deadline, "B never learned the new name");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    a.crash_and_restart();
    assert_eq!(a.machine().await.name, "Rome", "{}", a.log());
}
