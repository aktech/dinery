//! Connecting GitHub as a GitHub App through a real dined, against a
//! stand-in for GitHub's API: the owner creates the fleet's app once from
//! its manifest, installs it on an account, and the connection's token is
//! minted by the control plane from then on. No sign-in is ever repeated,
//! and the app's private key and the tokens never leave the machine.

use crate::common;
use common::fake::World;
use dine_proto::{Request, Response};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const REDIRECT: &str = "https://dine.example.com/connectors/callback";
const KEY: &str = include_str!("fixtures/github-app-test-key.pem");

/// A stand-in for api.github.com: the manifest conversion, one
/// installation (42, of account `octo-org`) and its access tokens. Every
/// request's first line is recorded.
async fn fake_github() -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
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
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&req).to_string();
                let line = text.lines().next().unwrap_or_default().to_owned();
                log.lock().unwrap().push(line.clone());
                let (status, body) = if line
                    .starts_with("POST /app-manifests/the-code/conversions ")
                {
                    (
                        201,
                        serde_json::json!({
                            "id": 7,
                            "slug": "dine-fleet",
                            "name": "dine fleet",
                            "client_id": "Iv23liEXAMPLE",
                            "client_secret": "unused-client-secret",
                            "webhook_secret": null,
                            "pem": KEY,
                            "html_url": "https://github.com/apps/dine-fleet",
                            "owner": { "login": "alice", "id": 1 },
                        })
                        .to_string(),
                    )
                } else if line.starts_with("GET /app/installations/42 ") {
                    (
                        200,
                        serde_json::json!({
                            "id": 42,
                            "account": { "login": "octo-org", "id": 9, "type": "Organization" },
                            "repository_selection": "selected",
                            "permissions": { "contents": "write", "metadata": "read" },
                        })
                        .to_string(),
                    )
                } else if line.starts_with("POST /app/installations/42/access_tokens ") {
                    (
                        201,
                        r#"{"token":"ghs_minted_by_the_control_plane","expires_at":"2099-01-01T00:00:00Z"}"#.to_owned(),
                    )
                } else {
                    (404, r#"{"message":"Not Found"}"#.to_owned())
                };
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

fn vault_of(home: &std::path::Path) -> dine::vault::Vault {
    dine::vault::Vault::on(common::state_db(home))
}

fn query(url: &str, key: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).unwrap();
    u.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

#[tokio::test]
async fn the_owner_creates_the_app_once_installs_it_and_its_token_is_minted_on_the_control_plane() {
    let (api, seen) = fake_github().await;
    let w = World::start_with(vec![("DINE_GITHUB_API".into(), api)]);

    // 1. Create the app: the browser posts the manifest to GitHub.
    let (action, manifest) = match w
        .d
        .request(Request::GithubAppBegin {
            redirect_uri: REDIRECT.into(),
            org: None,
        })
        .await
    {
        Response::GithubAppForm { action, manifest } => (action, manifest),
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    assert!(
        action.starts_with("https://github.com/settings/apps/new?state="),
        "{action}"
    );
    let state = query(&action, "state").unwrap();
    let m: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(m["redirect_url"], REDIRECT);
    assert_eq!(m["setup_url"], REDIRECT);
    assert_eq!(m["public"], false);
    assert_eq!(m["hook_attributes"]["active"], false);
    assert_eq!(m["default_permissions"]["contents"], "write");
    assert_eq!(m["default_permissions"]["pull_requests"], "write");

    // An organization's app is made in its own settings.
    match w
        .d
        .request(Request::GithubAppBegin {
            redirect_uri: REDIRECT.into(),
            org: Some("octo-org".into()),
        })
        .await
    {
        Response::GithubAppForm { action, .. } => assert!(
            action
                .starts_with("https://github.com/organizations/octo-org/settings/apps/new?state="),
            "{action}"
        ),
        other => panic!("{other:?}"),
    }

    // 2. GitHub comes back with a code: dine converts it and sends the
    //    browser on to install the app.
    let install = match w
        .d
        .request(Request::ConnectFinish {
            state: state.clone(),
            code: Some("the-code".into()),
            error: None,
        })
        .await
    {
        Response::ConnectStart { url } => url,
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    assert_eq!(
        install,
        "https://github.com/apps/dine-fleet/installations/new"
    );

    // The app is listed by its name; its key is never sent back.
    match w.d.request(Request::ConnectorList).await {
        Response::Connectors { github_app, .. } => {
            let app = github_app.expect("the app is listed");
            assert_eq!(app.slug, "dine-fleet");
            assert_eq!(app.owner, "alice");
            assert_eq!(app.install_url, install);
        }
        other => panic!("{other:?}"),
    }

    // Once the app exists, Connect goes straight to installing it.
    match w
        .d
        .request(Request::GithubAppBegin {
            redirect_uri: REDIRECT.into(),
            org: None,
        })
        .await
    {
        Response::ConnectStart { url } => assert_eq!(url, install),
        other => panic!("{other:?}"),
    }

    // 3. Installed: GitHub names the installation; dine asks GitHub, as the
    //    app, which account it is, and mints its first token.
    let info = match w
        .d
        .request(Request::GithubInstalled {
            installation_id: 42,
        })
        .await
    {
        Response::Connected { credential } => credential,
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    assert_eq!(info.env, "GH_TOKEN");
    let conn = info.connection.as_ref().unwrap();
    assert_eq!(conn.provider, "github");
    assert_eq!(conn.account, "octo-org");
    let o = info
        .oauth
        .as_ref()
        .expect("renewed like any refreshed token");
    assert!(o.expires > 4_000_000_000, "{o:?}");
    // When it was last renewed shows beside when it next is.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(
        o.renewed.is_some_and(|r| r + 60 >= now && r <= now),
        "{o:?}"
    );

    // The vault holds the minted token and the key; no answer carries either.
    let stored = vault_of(&w.d.home)
        .list()
        .unwrap()
        .into_iter()
        .find(|c| c.name == info.name)
        .unwrap();
    assert_eq!(stored.value, "ghs_minted_by_the_control_plane");
    let key = data_encoding::BASE64
        .decode(stored.oauth.as_ref().unwrap().client_secret.as_bytes())
        .unwrap();
    assert_eq!(key, KEY.as_bytes(), "the app's key is kept for minting");
    for r in [Request::ConnectorList, Request::CredList] {
        let text = format!("{:?}", w.d.request(r).await);
        let sealed = &stored.oauth.as_ref().unwrap().client_secret[..40];
        assert!(
            !text.contains("PRIVATE KEY") && !text.contains(sealed) && !text.contains("ghs_minted"),
            "{text}"
        );
    }
    let lines = seen.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("GET /app/installations/42 ")),
        "{lines:?}"
    );

    // An installation that is not this app's is refused.
    match w
        .d
        .request(Request::GithubInstalled {
            installation_id: 99,
        })
        .await
    {
        Response::Error { message } => assert!(message.contains("installation"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_manifest_code_for_a_state_dine_did_not_start_is_refused() {
    let (api, seen) = fake_github().await;
    let w = World::start_with(vec![("DINE_GITHUB_API".into(), api)]);
    match w
        .d
        .request(Request::ConnectFinish {
            state: "made-up".into(),
            code: Some("the-code".into()),
            error: None,
        })
        .await
    {
        Response::Error { .. } => {}
        other => panic!("{other:?}"),
    }
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing was sent to GitHub"
    );
}
