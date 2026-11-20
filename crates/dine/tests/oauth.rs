//! dined refreshes an OAuth credential itself, against a stand-in for
//! Google's token endpoint that answers like the real one.

use dine::oauth::{Refresh, RefreshError, refresh};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A token endpoint answering every POST with `status` and `body`; each
/// request's form body is recorded.
async fn token_endpoint(status: u16, body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", l.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let log = log.clone();
            tokio::spawn(async move {
                let mut req = Vec::new();
                let mut buf = vec![0u8; 8192];
                // Read the head, then as many body bytes as it announces.
                loop {
                    let n = s.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&req).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if body.len() >= len || n == 0 {
                            log.lock()
                                .unwrap()
                                .push(format!("{}\n{body}", head.lines().next().unwrap()));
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

fn stored(token_url: &str) -> Refresh {
    Refresh {
        token_url: token_url.into(),
        client_id: "client-1.apps.example".into(),
        client_secret: "placeholder-client-secret".into(),
        refresh_token: "placeholder-refresh-token".into(),
        scopes: vec![],
        expires: 0,
        error: None,
        refused: false,
        ..Default::default()
    }
}

fn form(body: &str) -> Vec<(String, String)> {
    form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect()
}

#[tokio::test]
async fn a_refresh_posts_the_refresh_token_in_the_body_and_returns_a_short_lived_token() {
    let (url, seen) = token_endpoint(
        200,
        r#"{"access_token":"ya29.placeholder-access","expires_in":3599,"scope":"https://www.googleapis.com/auth/gmail.readonly","token_type":"Bearer"}"#,
    )
    .await;
    let fresh = refresh(&dine::push::http_client().unwrap(), &stored(&url), 1_000)
        .await
        .unwrap();
    assert_eq!(fresh.access_token, "ya29.placeholder-access");
    assert_eq!(fresh.expires, 1_000 + 3599);
    assert_eq!(
        fresh.scopes,
        vec!["https://www.googleapis.com/auth/gmail.readonly"]
    );
    assert_eq!(fresh.refresh_token, None, "Google keeps the refresh token");

    let seen = seen.lock().unwrap();
    let (line, body) = seen[0].split_once('\n').unwrap();
    assert!(line.starts_with("POST /token "), "{line}");
    let f = form(body);
    let get = |k: &str| f.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("grant_type"), Some("refresh_token"));
    assert_eq!(get("refresh_token"), Some("placeholder-refresh-token"));
    assert_eq!(get("client_id"), Some("client-1.apps.example"));
    assert_eq!(get("client_secret"), Some("placeholder-client-secret"));
}

#[tokio::test]
async fn a_new_refresh_token_in_the_answer_is_kept() {
    let (url, _) = token_endpoint(
        200,
        r#"{"access_token":"a2","expires_in":60,"scope":"openid email","refresh_token":"rotated-placeholder"}"#,
    )
    .await;
    let fresh = refresh(&dine::push::http_client().unwrap(), &stored(&url), 0)
        .await
        .unwrap();
    assert_eq!(fresh.refresh_token.as_deref(), Some("rotated-placeholder"));
    assert_eq!(fresh.scopes, vec!["openid", "email"]);
}

#[tokio::test]
async fn a_revoked_refresh_token_is_refused_with_googles_reason_and_no_token() {
    let (url, _) = token_endpoint(
        400,
        r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#,
    )
    .await;
    match refresh(&dine::push::http_client().unwrap(), &stored(&url), 0).await {
        Err(RefreshError::Refused(why)) => {
            assert!(
                why.contains("invalid_grant") && why.contains("expired or revoked"),
                "{why}"
            )
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_server_error_or_no_answer_is_a_failure_to_try_again_not_a_refusal() {
    let (url, _) = token_endpoint(503, r#"{"error":"backend"}"#).await;
    assert!(matches!(
        refresh(&dine::push::http_client().unwrap(), &stored(&url), 0).await,
        Err(RefreshError::Failed(_))
    ));
    let nobody = stored("http://127.0.0.1:9/token");
    assert!(matches!(
        refresh(&dine::push::http_client().unwrap(), &nobody, 0).await,
        Err(RefreshError::Failed(_))
    ));
}

#[tokio::test]
async fn an_answer_without_an_access_token_is_a_failure() {
    let (url, _) = token_endpoint(200, r#"{"expires_in":3599}"#).await;
    assert!(matches!(
        refresh(&dine::push::http_client().unwrap(), &stored(&url), 0).await,
        Err(RefreshError::Failed(_))
    ));
}

#[test]
fn a_token_is_refreshed_ahead_of_its_expiry() {
    let mut r = stored("https://oauth2.example/token");
    r.expires = 10_000;
    assert!(!r.due(10_000 - dine::oauth::MARGIN_SECS - 1));
    assert!(r.due(10_000 - dine::oauth::MARGIN_SECS));
    r.expires = 0;
    assert!(r.due(0), "never refreshed yet");
}

#[test]
fn the_debug_form_never_holds_the_secrets() {
    let text = format!("{:?}", stored("https://oauth2.example/token"));
    assert!(
        !text.contains("placeholder-client-secret") && !text.contains("placeholder-refresh-token"),
        "{text}"
    );
}
