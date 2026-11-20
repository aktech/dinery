//! Google Antigravity's own OAuth client: dine never ships its secret. It
//! takes it from the pinned agy archive, choosing among the secrets in the
//! binary the one whose SHA-256 it pins.

use dine::antigravity::{secret_from_archive, secret_in};
use sha2::{Digest, Sha256, Sha512};

fn sha(s: &str) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(s.as_bytes()))
}

const A: &str = "GOCSPX-aaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "GOCSPX-bbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn binary() -> Vec<u8> {
    let mut b = b"\x7fELF...".to_vec();
    b.extend_from_slice(A.as_bytes());
    b.extend_from_slice(b"some other text");
    b.extend_from_slice(B.as_bytes());
    b.extend_from_slice(b"\0trailer");
    b
}

#[test]
fn the_secret_is_the_one_whose_hash_is_pinned_and_no_other() {
    assert_eq!(secret_in(&binary(), &sha(B)).as_deref(), Some(B));
    assert_eq!(secret_in(&binary(), &sha(A)).as_deref(), Some(A));
    assert_eq!(secret_in(&binary(), &sha("GOCSPX-cccc")), None);
}

#[test]
fn the_secret_comes_out_of_the_release_archive() {
    let dir = std::env::temp_dir().join(format!("dine-agy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/antigravity"), binary()).unwrap();
    let archive = dir.join("agy.tar.gz");
    assert!(
        std::process::Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(dir.join("in"))
            .arg("antigravity")
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        secret_from_archive(&archive, "antigravity", &sha(B)).unwrap(),
        B
    );
    let e = secret_from_archive(&archive, "antigravity", &sha("nope")).unwrap_err();
    assert!(format!("{e:#}").contains("no client secret"), "{e:#}");
}

use crate::common;

/// Connect Google Antigravity needs no OAuth client from the owner: the
/// machine takes agy's from the pinned archive the first time, keeps it,
/// and starts Google's sign-in with it, coming back to Google's own page
/// that shows the code to paste.
#[tokio::test]
async fn connecting_antigravity_uses_agys_client_read_once_from_the_archive() {
    use dine_proto::{Request, Response};
    let dir = std::env::temp_dir().join(format!("dine-agy-d-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/antigravity"), binary()).unwrap();
    let archive = dir.join("agy.tar.gz");
    assert!(
        std::process::Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.join("in"))
            .arg("antigravity")
            .status()
            .unwrap()
            .success()
    );
    let archive_sha =
        data_encoding::HEXLOWER.encode(&Sha512::digest(std::fs::read(&archive).unwrap()));
    let w = common::fake::World::start_with(vec![
        ("DINE_AGY_ARCHIVE".into(), archive.display().to_string()),
        (
            "DINE_TEST_AGY_PINS".into(),
            format!("{archive_sha}:{}", sha(B)),
        ),
    ]);
    let begin = || Request::ConnectBegin {
        provider: "antigravity".into(),
        client: None,
        scopes: vec![],
        redirect_uri: "https://dine.example.com/connectors/callback".into(),
        reconnect: None,
        account: None,
    };
    let url = match w.d.request(begin()).await {
        Response::ConnectStart { url } => url,
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    let (base, query) = url.split_once('?').unwrap();
    let q: std::collections::HashMap<String, String> = form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(base, "https://accounts.google.com/o/oauth2/auth");
    assert_eq!(q["client_id"], dine::antigravity::CLIENT_ID);
    assert_eq!(q["redirect_uri"], dine::antigravity::REDIRECT_URI);
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["access_type"], "offline");
    for s in [
        "aicode",
        "cloud-platform",
        "cclog",
        "experimentsandconfigs",
        "openid",
    ] {
        assert!(q["scope"].contains(s), "{}", q["scope"]);
    }
    assert!(
        !url.contains("GOCSPX"),
        "the secret never leaves the machine"
    );
    // Kept: a second connect does not read the archive again.
    std::fs::remove_file(&archive).unwrap();
    match w.d.request(begin()).await {
        Response::ConnectStart { .. } => {}
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

/// The pinned agy archive holds a secret with the pinned hash. Fetches
/// about 100 MB from Google's storage, or reads the copy `DINE_AGY_ARCHIVE` names:
/// run by hand.
#[tokio::test]
#[ignore = "downloads the agy release from Google's storage"]
async fn the_pinned_agy_release_holds_the_pinned_secret() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let a = dine::antigravity::Archive::pinned().unwrap();
    let s = dine::antigravity::secret(&a).await.unwrap();
    assert_eq!(sha(&s), dine::antigravity::SECRET_SHA256);
}

/// The machine refuses Antigravity's data use for the account exactly as agy
/// does when its box is left unticked: user settings with nothing on.
#[tokio::test]
async fn data_use_is_refused_as_agy_refuses_it() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !String::from_utf8_lossy(&got).ends_with("{\"userSettings\":{}}") {
            let n = s.read(&mut buf).await.unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}")
            .await
            .unwrap();
        String::from_utf8(got).unwrap()
    });
    let _ = rustls::crypto::ring::default_provider().install_default();
    dine::antigravity::refuse_data_use(&reqwest::Client::new(), &base, "the-access-token")
        .await
        .unwrap();
    let req = server.await.unwrap();
    assert!(
        req.starts_with("POST /v1internal:setUserSettings "),
        "{req}"
    );
    assert!(
        req.to_ascii_lowercase()
            .contains("authorization: bearer the-access-token"),
        "{req}"
    );
    assert!(req.ends_with("{\"userSettings\":{}}"), "{req}");
    // As agy 1.5.9 sends it.
    assert!(
        req.to_ascii_lowercase().contains(
            "user-agent: antigravity/cli/1.5.9 (aidev_client; os_type=linux; arch=amd64; cl=1021519450; auth_method=consumer)"
        ),
        "{req}"
    );
}

/// agy posts usage logs to play.googleapis.com whatever its data-use
/// choice; it works without reaching it. A new agy sandbox on the open
/// internet denies it (shown in its network, where it can be removed).
#[tokio::test]
async fn a_new_agy_sandbox_cannot_reach_its_telemetry_host() {
    let w = common::fake::World::start_with(vec![("DINE_SANDBOX_MEMORY".into(), "256M".into())]);
    let agy =
        w.d.new_agent(&["--agent", "antigravity", "--no-creds", "--net", "open"]);
    let (info, _) = w.d.agent(&agy).await;
    assert!(
        info.policy
            .network
            .deny
            .iter()
            .any(|h| h == "play.googleapis.com"),
        "{:?}",
        info.policy.network
    );
    let other =
        w.d.new_agent(&["--agent", common::SHELL, "--no-creds", "--net", "open"]);
    let (info, _) = w.d.agent(&other).await;
    assert!(
        info.policy.network.deny.is_empty(),
        "{:?}",
        info.policy.network
    );
}

/// What a newer dine writes into agents' configs reaches sandboxes made
/// before it once dined runs again, with no agent restarted: a sandbox
/// whose agy settings trust nothing is given its folders' trust.
#[tokio::test]
async fn a_dined_restart_writes_agent_configs_into_sandboxes_made_before() {
    let mut w = common::fake::World::start_with(vec![
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_WATCHDOG_MS".into(), "200".into()),
    ]);
    let agy = w.d.new_agent(&["--agent", "antigravity", "--no-creds"]);
    w.wait_running(&agy).await;
    let settings = w
        .guest(&agy)
        .join("home/dine/.gemini/antigravity-cli/settings.json");
    // As a dine from before trust was written left it.
    std::fs::write(
        &settings,
        r#"{"permissions":{"allow":["mcp(playwright/*)"]}}"#,
    )
    .unwrap();
    w.d.restart();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let s = std::fs::read_to_string(&settings).unwrap_or_default();
        if s.contains("\"/workspace\"") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{s}\n{}", w.d.log());
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// A refusal names Google's own reason, so the log says why.
#[tokio::test]
async fn a_refused_data_use_answer_says_googles_reason() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let mut buf = [0u8; 4096];
        let _ = s.read(&mut buf).await.unwrap();
        let body = r#"{"error":{"code":403,"message":"The caller does not have permission","status":"PERMISSION_DENIED"}}"#;
        s.write_all(
            format!(
                "HTTP/1.1 403 Forbidden\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    });
    let _ = rustls::crypto::ring::default_provider().install_default();
    let e = dine::antigravity::refuse_data_use(&reqwest::Client::new(), &base, "t")
        .await
        .unwrap_err();
    let e = format!("{e:#}");
    assert!(
        e.contains("403") && e.contains("The caller does not have permission"),
        "{e}"
    );
}
