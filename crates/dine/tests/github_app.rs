//! A GitHub App connection: the control plane holds the app's private key
//! and mints installation tokens from it, against a stand-in for GitHub's
//! API that answers like the real one. Nothing here needs signing in again.

use dine::github_app;
use dine::oauth::{Refresh, RefreshError, refresh};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A throwaway RSA key made for these tests only (PKCS#1, as GitHub gives).
const KEY: &str = include_str!("fixtures/github-app-test-key.pem");

/// One recorded request: its first line, headers and body.
type Seen = Arc<Mutex<Vec<String>>>;

/// An API answering every request with `status` and `body`.
async fn api(status: u16, body: &'static str) -> (String, Seen) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let log = log.clone();
            tokio::spawn(async move {
                let mut req = Vec::new();
                let mut buf = vec![0u8; 8192];
                loop {
                    let n = s.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&req).to_string();
                    if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if rest.len() >= len || n == 0 {
                            log.lock().unwrap().push(text.clone());
                            break;
                        }
                    }
                }
                let out = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
            });
        }
    });
    (url, seen)
}

fn installation(api: &str) -> Refresh {
    github_app::installation_refresh(api, "Iv23liEXAMPLE", KEY, 42)
}

fn jwt_of(request: &str) -> String {
    request
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .starts_with("authorization: bearer ")
                .then(|| l["authorization: bearer ".len()..].trim().to_owned())
        })
        .expect("a bearer JWT")
}

fn claims(jwt: &str) -> serde_json::Value {
    let part = jwt.split('.').nth(1).unwrap();
    serde_json::from_slice(
        &data_encoding::BASE64URL_NOPAD
            .decode(part.as_bytes())
            .unwrap(),
    )
    .unwrap()
}

/// Whether `jwt` is RS256-signed by [`KEY`].
fn signed_with_key(jwt: &str) -> bool {
    use rustls::pki_types::{PrivateKeyDer, pem::PemObject};
    let Ok(PrivateKeyDer::Pkcs1(der)) = PrivateKeyDer::from_pem_slice(KEY.as_bytes()) else {
        panic!("the fixture is a PKCS#1 key")
    };
    let pair = ring::signature::RsaKeyPair::from_der(der.secret_pkcs1_der()).unwrap();
    let (signed, sig) = jwt.rsplit_once('.').unwrap();
    let header: serde_json::Value = serde_json::from_slice(
        &data_encoding::BASE64URL_NOPAD
            .decode(signed.split('.').next().unwrap().as_bytes())
            .unwrap(),
    )
    .unwrap();
    header["alg"] == "RS256"
        && ring::signature::UnparsedPublicKey::new(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            ring::signature::KeyPair::public_key(&pair).as_ref(),
        )
        .verify(
            signed.as_bytes(),
            &data_encoding::BASE64URL_NOPAD
                .decode(sig.as_bytes())
                .unwrap(),
        )
        .is_ok()
}

#[tokio::test]
async fn an_installation_token_is_minted_with_the_apps_signed_jwt() {
    let (url, seen) = api(
        201,
        r#"{"token":"ghs_installationtoken","expires_at":"2026-11-26T13:00:00Z","permissions":{"contents":"write"}}"#,
    )
    .await;
    let now = 1_795_000_000;
    let fresh = refresh(
        &dine::push::http_client().unwrap(),
        &installation(&url),
        now,
    )
    .await
    .unwrap();
    assert_eq!(fresh.access_token, "ghs_installationtoken");
    assert_eq!(
        fresh.expires,
        "2026-11-26T13:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second() as u64
    );
    let req = seen.lock().unwrap()[0].clone();
    assert!(
        req.starts_with("POST /app/installations/42/access_tokens "),
        "{req}"
    );
    // Signed by the app: iss is its client ID, iat a minute back for clock
    // drift, and it lasts under GitHub's 10-minute limit.
    let jwt = jwt_of(&req);
    let c = claims(&jwt);
    assert_eq!(c["iss"], "Iv23liEXAMPLE");
    assert_eq!(c["iat"], now - 60);
    assert!(c["exp"].as_u64().unwrap() <= now + 600);
    assert!(
        signed_with_key(&jwt),
        "the JWT is signed with the app's key"
    );
    // Nothing of the key goes anywhere.
    assert!(!req.contains("PRIVATE KEY"));
}

#[tokio::test]
async fn a_removed_installation_is_refused_so_the_owner_is_told() {
    let (url, _) = api(404, r#"{"message":"Not Found"}"#).await;
    let e = refresh(
        &dine::push::http_client().unwrap(),
        &installation(&url),
        1_795_000_000,
    )
    .await
    .unwrap_err();
    let RefreshError::Refused(why) = e else {
        panic!("not refused: {e}")
    };
    assert!(why.contains("installation"), "{why}");
}

#[tokio::test]
async fn github_being_down_is_tried_again() {
    let (url, _) = api(503, r#"{"message":"Service Unavailable"}"#).await;
    let e = refresh(
        &dine::push::http_client().unwrap(),
        &installation(&url),
        1_795_000_000,
    )
    .await
    .unwrap_err();
    assert!(matches!(e, RefreshError::Failed(_)), "{e}");
}
