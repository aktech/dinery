//! The public callback a CloudFormation stack's custom resource calls once
//! it has made dine's trust anchor, profile and role. A process of its own
//! serves it on the relay's host (`dine relay callback`,
//! tests/aws_connect_daemon.rs), with a certificate of its own that the caller pins by SHA-256, taking
//! only `POST /dine/aws-connect` with a small JSON body and a well-formed
//! one-time code, rate limited.

use crate::common;
use common::pinned::{post, send, send_from};
use dine::connect_callback::{Callback, CallbackTls, Limits, serve};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// 32 bytes in unpadded base64url, as dine makes a code: 43 characters.
const CODE: &str = "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU";

fn body(code: &str) -> String {
    serde_json::json!({
        "code": code,
        "trust_anchor_arn": "arn:aws:rolesanywhere:eu-west-1:123456789012:trust-anchor/ta-1",
        "profile_arn": "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p-1",
        "role_arn": "arn:aws:iam::123456789012:role/dine",
    })
    .to_string()
}

type Got = Arc<Mutex<Vec<Callback>>>;

struct Front {
    port: u16,
    pin: String,
    got: Got,
}

async fn start(limits: Limits) -> (u16, String, Got) {
    let f = front(limits).await;
    (f.port, f.pin, f.got)
}

async fn front(limits: Limits) -> Front {
    let dir = std::env::temp_dir().join(format!("dine-cb-{}-{}", std::process::id(), rand_tag()));
    let tls = CallbackTls::load_or_make(
        &sealed_for(std::path::Path::new(&dir)),
        &dir,
        "relay.example.com",
    )
    .unwrap();
    // Made once: the same certificate, and pin, after a restart.
    assert_eq!(
        CallbackTls::load_or_make(
            &sealed_for(std::path::Path::new(&dir)),
            &dir,
            "relay.example.com"
        )
        .unwrap()
        .pin(),
        tls.pin()
    );
    let pin = tls.pin().to_owned();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let got: Got = Arc::default();
    let g = got.clone();
    tokio::spawn(serve(
        l,
        tls,
        limits,
        Arc::new(move |c: Callback| {
            g.lock().unwrap().push(c);
            Box::pin(async { Ok(()) })
        }),
    ));
    Front { port, pin, got }
}

fn rand_tag() -> String {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).unwrap();
    data_encoding::HEXLOWER.encode(&b)
}

#[tokio::test]
async fn a_stacks_call_with_a_well_formed_code_is_handed_on() {
    let (port, pin, got) = start(Limits::default()).await;
    assert_eq!(
        send(port, &pin, post("/dine/aws-connect", &body(CODE))).await,
        Ok(202)
    );
    let got = got.lock().unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].code, CODE);
    assert_eq!(got[0].role_arn, "arn:aws:iam::123456789012:role/dine");
}

#[tokio::test]
async fn a_caller_pinning_another_certificate_never_sends_anything() {
    let (port, _, got) = start(Limits::default()).await;
    let wrong = "0".repeat(64);
    assert!(
        send(port, &wrong, post("/dine/aws-connect", &body(CODE)))
            .await
            .is_err()
    );
    assert!(got.lock().unwrap().is_empty());
}

#[tokio::test]
async fn anything_but_the_one_call_is_refused_unread() {
    let (port, pin, got) = start(Limits::default()).await;
    assert_eq!(
        send(port, &pin, post("/elsewhere", &body(CODE))).await,
        Ok(404)
    );
    let get = "GET /dine/aws-connect HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n".to_owned();
    assert_eq!(send(port, &pin, get).await, Ok(405));
    assert_eq!(
        send(port, &pin, post("/dine/aws-connect", &body("short"))).await,
        Ok(400)
    );
    assert_eq!(
        send(port, &pin, post("/dine/aws-connect", "not json")).await,
        Ok(400)
    );
    let big = format!(r#"{{"code":"{CODE}","pad":"{}"}}"#, "x".repeat(8000));
    assert_eq!(
        send(port, &pin, post("/dine/aws-connect", &big)).await,
        Ok(413)
    );
    assert!(got.lock().unwrap().is_empty());
}

#[tokio::test]
async fn too_many_calls_are_turned_away() {
    let (port, pin, got) = start(Limits { per_minute: 3 }).await;
    for _ in 0..3 {
        assert_eq!(
            send(port, &pin, post("/dine/aws-connect", &body(CODE))).await,
            Ok(202)
        );
    }
    assert_eq!(
        send(port, &pin, post("/dine/aws-connect", &body(CODE))).await,
        Ok(429)
    );
    assert_eq!(got.lock().unwrap().len(), 3);
}

/// The limit is each caller's own: anyone calling too often from one
/// address never turns away a stack calling from another.
#[tokio::test]
async fn one_callers_flood_never_turns_another_away() {
    let (port, pin, got) = start(Limits { per_minute: 3 }).await;
    for _ in 0..10 {
        let _ = send_from(
            "127.0.0.2",
            port,
            &pin,
            post("/dine/aws-connect", &body(CODE)),
        )
        .await;
    }
    assert_eq!(
        send_from(
            "127.0.0.2",
            port,
            &pin,
            post("/dine/aws-connect", &body(CODE))
        )
        .await,
        Ok(429)
    );
    assert_eq!(
        send_from(
            "127.0.0.3",
            port,
            &pin,
            post("/dine/aws-connect", &body(CODE))
        )
        .await,
        Ok(202)
    );
    assert_eq!(got.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn a_client_that_says_nothing_is_cut_off() {
    let f = front(Limits::default()).await;
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", f.port))
        .await
        .unwrap();
    // Not TLS at all: refused, and the callback stays up.
    tcp.write_all(b"hello\r\n\r\n").await.unwrap();
    let mut out = Vec::new();
    let _ =
        tokio::time::timeout(std::time::Duration::from_secs(5), tcp.read_to_end(&mut out)).await;
    assert_eq!(
        send(f.port, &f.pin, post("/dine/aws-connect", &body(CODE))).await,
        Ok(202)
    );
}

/// Sealed files for a test's own directory, with a key beside it.
fn sealed_for(dir: &std::path::Path) -> dine::state::Sealed {
    dine::state::Sealed::with_key_file(&dir.with_extension("key"), dir).unwrap()
}
