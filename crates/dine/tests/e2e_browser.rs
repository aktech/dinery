//! The sandbox's Chrome, reached over the DevTools protocol through a tunnel.

use crate::common;
use common::{Dine, SHELL};
use dine_proto::{Request, Response};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn devtools_get(
    d: &Dine,
    ws: &dine_proto::WorkspaceId,
    path: &str,
) -> anyhow::Result<String> {
    devtools(d, ws, "GET", path).await
}

async fn devtools(
    d: &Dine,
    ws: &dine_proto::WorkspaceId,
    method: &str,
    path: &str,
) -> anyhow::Result<String> {
    let mut c = d.client().await;
    let s = c
        .raw(&Request::Tunnel {
            workspace: ws.clone(),
            port: 9222,
        })
        .await?;
    s.write_all(
        format!("{method} {path} HTTP/1.1\r\nHost: localhost:9222\r\nConnection: close\r\n\r\n")
            .as_bytes(),
    )
    .await?;
    // Chrome keeps the connection open, so read by Content-Length.
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut chunk)).await??;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&buf);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head.lines().find_map(|l| {
                l.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
            });
            if len.is_some_and(|len| body.len() >= len) {
                break;
            }
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn chrome_runs_in_the_sandbox_and_answers_devtools_through_the_tunnel() {
    let d = Dine::start();
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    assert_eq!(
        d.request(Request::Browser {
            workspace: agent.workspace.clone(),
            on: true
        })
        .await,
        Response::Ok
    );
    let (w, _) = d.agent(&agent).await;
    assert_eq!(w.browser_port, Some(9222));

    let mut t = d.attach(&agent).await;
    t.until("ready").await;
    let deadline = Instant::now() + Duration::from_secs(60);
    let version = loop {
        match devtools_get(&d, &agent.workspace, "/json/version").await {
            Ok(v) if v.contains("\"Browser\"") => break v,
            other if Instant::now() > deadline => {
                let inside = t.run("ps aux | grep -c [c]hromium; curl -s -m 3 localhost:9222/json/version | head -2; ls /run/dine").await;
                panic!("Chrome never answered: {other:?}\ninside the sandbox: {inside}");
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    assert!(version.contains("Chrome/"), "{version}");
    let pages = devtools_get(&d, &agent.workspace, "/json/list")
        .await
        .unwrap();
    assert!(pages.contains("\"type\": \"page\""), "{pages}");

    // The agents are wired to this Chrome through Playwright MCP.
    assert!(
        t.run("grep -c cdp-endpoint ~/.claude.json ~/.codex/config.toml")
            .await
            .contains(":1")
    );
    assert!(
        t.run("command -v playwright-mcp")
            .await
            .contains("/playwright-mcp")
    );

    // A preview key granted another port cannot reach DevTools.
    assert_eq!(
        d.request(Request::Browser {
            workspace: agent.workspace.clone(),
            on: false
        })
        .await,
        Response::Ok
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    let gone = devtools_get(&d, &agent.workspace, "/json/version")
        .await
        .unwrap_or_default();
    assert!(!gone.contains("Chrome/"), "Chrome stopped: {gone}");
}

#[tokio::test]
#[ignore = "boots real sandboxes: run scripts/e2e.sh"]
async fn chrome_trusts_https_when_the_sandbox_holds_a_credential() {
    let d = Dine::start();
    // A credential turns on msb's TLS interception for every HTTPS host.
    let add = Request::CredAdd {
        name: "echo".into(),
        env: "ECHO_TOKEN".into(),
        hosts: vec!["httpbin.org".into()],
        value: Some(format!("fake-{}", std::process::id())),
        headers: vec![],
    };
    assert_eq!(d.request(add).await, Response::Ok);
    let agent = d.new_agent(&["--agent", SHELL]);
    d.wait_started(&agent).await;
    assert_eq!(
        d.request(Request::Browser {
            workspace: agent.workspace.clone(),
            on: true
        })
        .await,
        Response::Ok
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    while !devtools_get(&d, &agent.workspace, "/json/version")
        .await
        .is_ok_and(|v| v.contains("Chrome/"))
    {
        assert!(Instant::now() < deadline, "Chrome never answered");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    devtools(
        &d,
        &agent.workspace,
        "PUT",
        "/json/new?https://example.com/",
    )
    .await
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let pages = devtools_get(&d, &agent.workspace, "/json/list")
            .await
            .unwrap_or_default();
        if pages.contains("Example Domain") {
            break;
        }
        assert!(Instant::now() < deadline, "the page never loaded: {pages}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
