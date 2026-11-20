//! A request this dined does not know (an app newer than the machine) is
//! answered with an error that says to update dine, never dropped in silence.

use crate::common;
use common::fake::World;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn a_request_this_machine_does_not_know_is_answered_with_an_error() {
    let w = World::start();
    let mut s = tokio::net::UnixStream::connect(w.d.home.join("dined.sock"))
        .await
        .unwrap();
    let body = br#"{"op":"from_a_newer_app","name":"x"}"#;
    s.write_all(&(body.len() as u32).to_be_bytes())
        .await
        .unwrap();
    s.write_all(body).await.unwrap();
    let mut len = [0u8; 4];
    s.read_exact(&mut len)
        .await
        .unwrap_or_else(|e| panic!("closed without a reply: {e}\n{}", w.d.log()));
    let mut reply = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut reply).await.unwrap();
    let r: dine_proto::Response = serde_json::from_slice(&reply).unwrap();
    match r {
        dine_proto::Response::Error { message } => {
            assert!(
                message.contains("from_a_newer_app") && message.contains("update dine"),
                "{message}"
            )
        }
        other => panic!("{other:?}"),
    }
}
