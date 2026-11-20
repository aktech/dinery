//! What a real dined asks GitHub during a session in the app, against a
//! stand-in GitHub that counts every request: a token stored, the New
//! agent screen opened again and again, the GitHub section and avatars
//! loaded, then nothing. `GithubUsage` says what was asked, and the
//! stand-in agrees.

use crate::common;
use dine_proto::{Request, Response};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PAGES: usize = 3;

/// A stand-in for api.github.com with an account, three pages of
/// repositories, GraphQL searches that find nothing, and the rate limit.
/// Every request is recorded as "METHOD path".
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
                let mut buf = vec![0u8; 65536];
                let mut n = 0;
                // The head, and a GraphQL body: one read may not hold both.
                loop {
                    let got = s.read(&mut buf[n..]).await.unwrap_or(0);
                    n += got;
                    let text = String::from_utf8_lossy(&buf[..n]);
                    let done = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        body.len() >= len
                    });
                    if got == 0 || done {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let mut words = head.split_whitespace();
                let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
                if path == "/" {
                    return;
                }
                log.lock().unwrap().push(format!("{method} {path}"));
                let page = |n: usize| {
                    format!(
                        r#"[{{"full_name":"alice/repo-{n}","pushed_at":"2026-0{n}-01T00:00:00Z"}}]"#
                    )
                };
                let route = path.split('?').next().unwrap_or("");
                let (status, extra, body): (&str, String, String) = match route {
                    "/user" => ("200 OK", String::new(), r#"{"login":"alice","id":7}"#.into()),
                    "/users/alice" => ("200 OK", String::new(), r#"{"login":"alice","id":7}"#.into()),
                    "/user/repos" => {
                        let n = path
                            .split("page=")
                            .nth(1)
                            .and_then(|p| p.parse().ok())
                            .unwrap_or(1usize);
                        let link = format!(
                            "link: <https://api.github.com/user/repos?per_page=100&page={PAGES}>; rel=\"last\"\r\n"
                        );
                        ("200 OK", link, page(n))
                    }
                    "/graphql" => (
                        "200 OK",
                        String::new(),
                        r#"{"data":{"viewer":{"login":"alice","avatarUrl":""},"search":{"nodes":[]}}}"#.into(),
                    ),
                    "/rate_limit" => (
                        "200 OK",
                        String::new(),
                        r#"{"resources":{"core":{"limit":5000,"remaining":4000,"used":1000,"reset":4102444800},"graphql":{"limit":5000,"remaining":4990,"used":10,"reset":4102444800}}}"#.into(),
                    ),
                    _ => ("404 Not Found", String::new(), "{}".into()),
                };
                let out = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
            });
        }
    });
    (url, seen)
}

fn asked(seen: &Arc<Mutex<Vec<String>>>, prefix: &str) -> usize {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|r| r.starts_with(prefix))
        .count()
}

#[tokio::test]
async fn a_session_in_the_app_asks_github_once_for_each_thing_and_says_so() {
    let (api, seen) = fake_github().await;
    let w = common::fake::World::start_with(vec![("DINE_GITHUB_API".into(), api)]);
    let d = &w.d;
    let add = Request::CredAdd {
        name: "github".into(),
        env: "GH_TOKEN".into(),
        hosts: vec!["github.com".into(), "api.github.com".into()],
        value: Some(format!("ghp_test{}", std::process::id())),
        headers: vec![],
    };
    assert_eq!(d.request(add).await, Response::Ok);

    // The New agent screen, opened five times: each asks for a refresh,
    // then asks again while the list loads.
    for _ in 0..5 {
        for _ in 0..200 {
            let r = d
                .request(Request::GithubRepos {
                    credential: None,
                    refresh: true,
                    name: None,
                })
                .await;
            match r {
                Response::Repos {
                    loading: false,
                    repos,
                } if repos.len() == PAGES => break,
                Response::Repos { .. } => tokio::time::sleep(Duration::from_millis(20)).await,
                other => panic!("{other:?}"),
            }
        }
    }
    // The GitHub section, three times, and the avatars on five page loads.
    for _ in 0..3 {
        assert!(matches!(
            d.request(Request::GithubFeed { refresh: false }).await,
            Response::GithubFeed { .. }
        ));
    }
    for _ in 0..5 {
        assert!(matches!(
            d.request(Request::Avatar).await,
            Response::Avatar { .. }
        ));
    }
    // Then nobody does anything.
    let before = seen.lock().unwrap().len();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        seen.lock().unwrap().len(),
        before,
        "nothing is asked while idle"
    );

    assert_eq!(
        asked(&seen, "GET /user/repos"),
        PAGES,
        "one listing, not six"
    );
    let user = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| *r == "GET /user")
        .count();
    assert_eq!(user, 1, "the identity check, shared with the avatar");
    assert_eq!(
        asked(&seen, "POST /graphql"),
        4,
        "one feed: its four searches"
    );

    let usage = match d.request(Request::GithubUsage).await {
        Response::GithubUsage { usage } => usage,
        other => panic!("{other:?}"),
    };
    let calls = |source: &str| {
        usage
            .dine
            .iter()
            .filter(|c| c.source == source && c.credential == "github")
            .map(|c| c.calls)
            .sum::<u64>()
    };
    assert_eq!(
        (
            calls("repo-list"),
            calls("identity"),
            calls("avatar"),
            calls("pr-feed")
        ),
        (PAGES as u64, 1, 0, 4),
        "{usage:?}"
    );
    let limit = &usage.limits[0];
    assert_eq!(limit.credential, "github");
    assert_eq!(
        limit.core.as_ref().map(|c| (c.used, c.remaining)),
        Some((1000, 4000))
    );
    // Asking the limit is free, and is the only thing the usage asked.
    assert_eq!(asked(&seen, "GET /rate_limit"), 1);
}
