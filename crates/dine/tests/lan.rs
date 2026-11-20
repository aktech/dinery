//! The gate in front of LAN previews: a one-time link becomes a cookie, and
//! only connections carrying it reach the sandbox.

use dine::lan::{Admit, Issuer, LanGate, choose_addr};
use iroh::SecretKey;
use std::net::Ipv4Addr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

/// Sends `request` through the gate and returns what it decided plus
/// whatever the gate wrote back to the browser.
async fn send(gate: &LanGate, request: &[u8]) -> (Admit, String) {
    let (mut browser, mut server) = duplex(64 * 1024);
    browser.write_all(request).await.unwrap();
    let admit = gate.admit(&mut server).await.unwrap();
    drop(server);
    let mut reply = String::new();
    browser.read_to_string(&mut reply).await.unwrap();
    (admit, reply)
}

fn open_link(token: &str) -> Vec<u8> {
    format!("GET /__dine/lan?t={token} HTTP/1.1\r\nHost: 10.0.0.5:41000\r\n\r\n").into_bytes()
}

fn cookie_from(reply: &str) -> String {
    reply
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|c| c.split(';').next())
        .unwrap_or_else(|| panic!("no cookie in {reply}"))
        .to_owned()
}

fn with_cookie(cookie: &str) -> Vec<u8> {
    format!("GET /app.js HTTP/1.1\r\nHost: 10.0.0.5:41000\r\nCookie: theme=dark; {cookie}\r\n\r\n")
        .into_bytes()
}

#[tokio::test]
async fn a_link_becomes_a_cookie_that_lets_requests_through_unchanged() {
    let gate = LanGate::new();
    let token = gate.issue(None);
    let (admit, reply) = send(&gate, &open_link(&token)).await;
    assert_eq!(admit, Admit::Answered);
    assert!(reply.starts_with("HTTP/1.1 302"), "{reply}");
    assert!(reply.contains("\r\nlocation: /\r\n"), "{reply}");
    let set = reply
        .lines()
        .find(|l| l.starts_with("set-cookie: "))
        .unwrap();
    assert!(
        set.contains("HttpOnly") && set.contains("SameSite=Strict"),
        "{set}"
    );

    let request = with_cookie(&cookie_from(&reply));
    let (admit, reply) = send(&gate, &request).await;
    assert_eq!(
        admit,
        Admit::Through(request),
        "the request is replayed byte for byte"
    );
    assert_eq!(reply, "", "the gate writes nothing on the way through");
}

#[tokio::test]
async fn a_link_works_once() {
    let gate = LanGate::new();
    let token = gate.issue(None);
    send(&gate, &open_link(&token)).await;
    let (admit, reply) = send(&gate, &open_link(&token)).await;
    assert_eq!(admit, Admit::Answered);
    assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
}

#[tokio::test]
async fn requests_without_the_cookie_are_refused() {
    let gate = LanGate::new();
    let token = gate.issue(None);
    let (_, reply) = send(&gate, &open_link(&token)).await;
    let cookie = cookie_from(&reply);
    let (name, _) = cookie.split_once('=').unwrap();

    for request in [
        b"GET / HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        with_cookie(&format!("{name}=0000")),
        with_cookie("dine_other=1234"),
    ] {
        let (admit, reply) = send(&gate, &request).await;
        assert_eq!(admit, Admit::Answered);
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
    }
}

#[tokio::test]
async fn another_gate_does_not_accept_this_gates_cookie() {
    let (a, b) = (LanGate::new(), LanGate::new());
    let (_, reply) = send(&a, &open_link(&a.issue(None))).await;
    let (admit, _) = send(&b, &with_cookie(&cookie_from(&reply))).await;
    assert_eq!(admit, Admit::Answered);
}

#[tokio::test]
async fn expired_links_and_sessions_are_refused() {
    let gate = LanGate::with_ttls(Duration::ZERO, Duration::from_secs(60));
    let (_, reply) = send(&gate, &open_link(&gate.issue(None))).await;
    assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");

    let gate = LanGate::with_ttls(Duration::from_secs(60), Duration::ZERO);
    let (_, reply) = send(&gate, &open_link(&gate.issue(None))).await;
    let (admit, _) = send(&gate, &with_cookie(&cookie_from(&reply))).await;
    assert_eq!(admit, Admit::Answered);
}

#[tokio::test]
async fn revoking_the_device_that_opened_it_ends_the_session() {
    let gate = LanGate::new();
    let phone = Issuer::Device(SecretKey::generate().public());
    let laptop = Issuer::Device(SecretKey::generate().public());
    let (_, reply) = send(&gate, &open_link(&gate.issue(Some(phone.clone())))).await;
    let request = with_cookie(&cookie_from(&reply));
    let unused = gate.issue(Some(phone.clone()));

    gate.keep_issuers(|k| k != &laptop);
    assert!(matches!(send(&gate, &request).await.0, Admit::Through(_)));
    gate.keep_issuers(|k| k != &phone);
    assert_eq!(send(&gate, &request).await.0, Admit::Answered);
    let (_, reply) = send(&gate, &open_link(&unused)).await;
    assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
}

#[tokio::test]
async fn an_oversized_request_head_is_refused() {
    let gate = LanGate::new();
    let mut request = b"GET / HTTP/1.1\r\nX-Pad: ".to_vec();
    request.resize(20_000, b'a');
    let (admit, reply) = send(&gate, &request).await;
    assert_eq!(admit, Admit::Answered);
    assert!(reply.starts_with("HTTP/1.1 431"), "{reply}");
}

#[test]
fn previews_listen_only_on_a_private_address() {
    let home = Some("10.0.0.5".parse().unwrap());
    let cloud = Some("203.0.113.7".parse().unwrap());
    assert_eq!(
        choose_addr(None, home),
        Ok(Some(Ipv4Addr::new(10, 0, 0, 5)))
    );
    assert_eq!(
        choose_addr(None, cloud),
        Ok(None),
        "a public address is never used"
    );
    assert_eq!(choose_addr(None, None), Ok(None));
    assert_eq!(choose_addr(Some("off"), home), Ok(None));
    assert_eq!(
        choose_addr(Some("10.0.0.2"), cloud),
        Ok(Some(Ipv4Addr::new(10, 0, 0, 2)))
    );
    // A tailnet address, so phones on the same tailnet can open previews.
    assert_eq!(
        choose_addr(Some("100.101.1.2"), None),
        Ok(Some(Ipv4Addr::new(100, 101, 1, 2)))
    );
    assert!(choose_addr(Some("203.0.113.7"), home).is_err());
    assert!(choose_addr(Some("0.0.0.0"), home).is_err());
    assert!(choose_addr(Some("my-laptop"), home).is_err());
}
