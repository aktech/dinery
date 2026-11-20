//! The web app on this machine's private network address, for a phone on
//! the same Wi-Fi: the owner's switch, kept across restarts of dined.

use dine::lan_app::LanApp;
use std::net::Ipv4Addr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("dine-lan-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn config() -> dine::lan_app::Config {
    Arc::new(|| {
        let mut m = serde_json::Map::new();
        m.insert(
            "machines".into(),
            serde_json::json!([{ "id": "m-1", "name": "machine-a" }]),
        );
        m
    })
}

async fn get(url: &str, method: &str, path: &str) -> std::io::Result<String> {
    let host = url.trim_start_matches("http://").trim_end_matches('/');
    let mut c = tokio::net::TcpStream::connect(host).await?;
    c.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
        .await?;
    let mut out = String::new();
    c.read_to_string(&mut out).await?;
    Ok(out)
}

#[tokio::test]
async fn serves_the_app_config_with_the_fleets_machines_and_nothing_else() {
    let dir = scratch("serve");
    let app = LanApp::new(&dir, Some(Ipv4Addr::LOCALHOST), 0);
    let url = app.set(true, config()).await.unwrap().expect("a URL");
    assert!(url.starts_with("http://127.0.0.1:"), "{url}");

    let reply = get(&url, "GET", "/config.json").await.unwrap();
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert!(reply.contains("content-security-policy: "), "{reply}");
    let body = reply.split("\r\n\r\n").nth(1).unwrap();
    let json: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(json["machines"][0]["name"], "machine-a");
    // A phone on plain http cannot run the preview service worker: it
    // opens previews through the machine's LAN gate instead.
    assert!(json.get("previewOrigin").is_none(), "{json}");

    assert!(
        get(&url, "GET", "/api/anything")
            .await
            .unwrap()
            .starts_with("HTTP/1.1 404")
    );
    assert!(
        get(&url, "POST", "/config.json")
            .await
            .unwrap()
            .starts_with("HTTP/1.1 405")
    );
}

#[tokio::test]
async fn the_switch_is_kept_across_restarts_and_off_stops_serving() {
    let dir = scratch("switch");
    // Off by default.
    let first = LanApp::new(&dir, Some(Ipv4Addr::LOCALHOST), 0);
    assert_eq!(first.resume(config()).await.unwrap(), None);
    let url = first.set(true, config()).await.unwrap().unwrap();
    assert_eq!(first.url(), Some(url.clone()));
    drop(first);

    // dined starts again: it serves again, without being asked.
    let again = LanApp::new(&dir, Some(Ipv4Addr::LOCALHOST), 0);
    let url = again.resume(config()).await.unwrap().expect("still on");
    assert!(
        get(&url, "GET", "/config.json")
            .await
            .unwrap()
            .starts_with("HTTP/1.1 200")
    );

    assert_eq!(again.set(false, config()).await.unwrap(), None);
    assert_eq!(again.url(), None);
    assert!(
        get(&url, "GET", "/config.json").await.is_err(),
        "still listening"
    );
    let after = LanApp::new(&dir, Some(Ipv4Addr::LOCALHOST), 0);
    assert_eq!(after.resume(config()).await.unwrap(), None);
}

#[tokio::test]
async fn a_machine_without_a_private_address_cannot_turn_it_on() {
    let dir = scratch("none");
    let app = LanApp::new(&dir, None, 0);
    let err = app.set(true, config()).await.unwrap_err();
    assert!(err.to_string().contains("private network address"), "{err}");
    assert_eq!(app.url(), None);
    // Nothing was switched on for a later start either.
    let later = LanApp::new(&dir, Some(Ipv4Addr::LOCALHOST), 0);
    assert_eq!(later.resume(config()).await.unwrap(), None);
}
