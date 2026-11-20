use dine::github::{
    FIRST_PAGE, Fetch, MAX_PAGES, MIN_REFRESH_MS, Page, RepoLists, STALE_MS, next_link, page_url,
};
use dine_proto::RepoInfo;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn repo(name: &str, pushed: &str) -> String {
    format!(
        r#"{{"full_name":"{name}","private":false,"fork":false,"archived":false,"pushed_at":"{pushed}"}}"#
    )
}

fn json(repos: &[(&str, &str)]) -> String {
    let items: Vec<String> = repos.iter().map(|(n, p)| repo(n, p)).collect();
    format!("[{}]", items.join(","))
}

fn names(r: &[RepoInfo]) -> Vec<&str> {
    r.iter().map(|r| r.name.as_str()).collect()
}

/// A fake GitHub: each address answers its body; an address in `held`
/// answers only once `release` is notified. Records every address asked,
/// and the ETag each was asked with. A page set with an ETag answers 304
/// to a request naming it.
#[derive(Clone)]
struct Fake {
    pages: Arc<Mutex<HashMap<String, Page>>>,
    held: Arc<Mutex<Vec<String>>>,
    open: Arc<tokio::sync::watch::Sender<bool>>,
    asked: Arc<Mutex<Vec<String>>>,
    etags: Arc<Mutex<Vec<Asked>>>,
}

/// An address asked, and the ETag it was asked with.
type Asked = (String, Option<String>);

impl Default for Fake {
    fn default() -> Self {
        Fake {
            pages: Arc::default(),
            held: Arc::default(),
            open: Arc::new(tokio::sync::watch::channel(false).0),
            asked: Arc::default(),
            etags: Arc::default(),
        }
    }
}

impl Fake {
    fn set(&self, url: &str, body: String, last: Option<usize>) {
        self.pages.lock().unwrap().insert(
            url.into(),
            Page {
                body,
                last,
                ..Page::default()
            },
        );
    }
    fn set_tagged(&self, url: &str, body: String, last: Option<usize>, etag: &str) {
        self.pages.lock().unwrap().insert(
            url.into(),
            Page {
                body,
                last,
                etag: Some(etag.into()),
                ..Page::default()
            },
        );
    }
    /// Every address asked and the ETag it named, in order asked.
    fn etags_asked(&self) -> Vec<Asked> {
        self.etags.lock().unwrap().clone()
    }
    fn hold(&self, url: &str) {
        self.held.lock().unwrap().push(url.into());
    }
    fn release(&self) {
        self.open.send_replace(true);
    }
    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
    fn fetch(&self) -> Fetch {
        let me = self.clone();
        Arc::new(move |url: String, etag: Option<String>| {
            let me = me.clone();
            Box::pin(async move {
                me.asked.lock().unwrap().push(url.clone());
                me.etags.lock().unwrap().push((url.clone(), etag.clone()));
                if me.held.lock().unwrap().contains(&url) {
                    let mut open = me.open.subscribe();
                    open.wait_for(|o| *o).await?;
                }
                let p = me.pages.lock().unwrap();
                let p = p
                    .get(&url)
                    .ok_or_else(|| anyhow::anyhow!("GitHub answered 404"))?;
                if etag.is_some() && etag == p.etag {
                    return Ok(Page {
                        etag: p.etag.clone(),
                        not_modified: true,
                        ..Page::default()
                    });
                }
                Ok(Page {
                    body: p.body.clone(),
                    next: p.next.clone(),
                    last: p.last,
                    etag: p.etag.clone(),
                    not_modified: false,
                })
            })
        })
    }
}

fn temp_file(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("dine-repos-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

/// Asks until the list stops loading.
async fn settled(l: &RepoLists, fetch: &Fetch, now: u64) -> Vec<RepoInfo> {
    for _ in 0..200 {
        let a = l.list("github", fetch.clone(), false, now).await.unwrap();
        if !a.loading {
            return a.repos;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the list never finished loading");
}

#[tokio::test]
async fn the_first_page_answers_while_the_rest_still_loads_then_all_pages_merge() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[
            ("alice/new", "2025-06-01T00:00:00Z"),
            ("alice/mid", "2025-03-01T00:00:00Z"),
        ]),
        Some(3),
    );
    gh.set(
        &page_url(2),
        json(&[
            ("example-org/old", "2024-01-01T00:00:00Z"),
            ("alice/mid", "2025-03-01T00:00:00Z"),
        ]),
        None,
    );
    gh.set(&page_url(3), json(&[("alice/never", "")]), None);
    gh.hold(&page_url(2));
    gh.hold(&page_url(3));
    let l = RepoLists::open(temp_file("first"));
    let fetch = gh.fetch();

    let a = l.list("github", fetch.clone(), false, 1_000).await.unwrap();
    assert_eq!(names(&a.repos), ["alice/new", "alice/mid"]);
    assert!(a.loading);

    gh.release();
    let all = settled(&l, &fetch, 1_000).await;
    assert_eq!(
        names(&all),
        ["alice/new", "alice/mid", "example-org/old", "alice/never"]
    );
}

#[tokio::test]
async fn a_known_list_answers_at_once_and_a_stale_one_refreshes_in_the_background() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    let l = RepoLists::open(temp_file("swr"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;
    let asked = gh.asked();

    // Fresh: no new request to GitHub.
    let a = l
        .list("github", fetch.clone(), false, STALE_MS - 1)
        .await
        .unwrap();
    assert_eq!(names(&a.repos), ["alice/a"]);
    assert_eq!(gh.asked(), asked);

    // Stale: the old list comes back without waiting for GitHub.
    gh.set(
        FIRST_PAGE,
        json(&[
            ("alice/b", "2025-02-01T00:00:00Z"),
            ("alice/a", "2025-01-01T00:00:00Z"),
        ]),
        None,
    );
    gh.hold(FIRST_PAGE);
    let later = STALE_MS + 1;
    let a = l.list("github", fetch.clone(), false, later).await.unwrap();
    assert_eq!(names(&a.repos), ["alice/a"]);
    assert!(a.loading);

    gh.release();
    assert_eq!(
        names(&settled(&l, &fetch, later).await),
        ["alice/b", "alice/a"]
    );
}

#[tokio::test]
async fn the_list_survives_a_restart() {
    let path = temp_file("disk");
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    let fetch = gh.fetch();
    settled(&RepoLists::open(path.clone()), &fetch, 0).await;
    let asked = gh.asked();

    let a = RepoLists::open(path)
        .list("github", fetch, false, 10)
        .await
        .unwrap();
    assert_eq!(names(&a.repos), ["alice/a"]);
    assert!(!a.loading);
    assert_eq!(gh.asked(), asked);
}

#[tokio::test]
async fn a_forgotten_credential_is_asked_again_even_after_a_restart() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    let path = temp_file("forget");
    let l = RepoLists::open(path.clone());
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;
    l.forget("github");
    gh.set(FIRST_PAGE, json(&[("bob/b", "2025-01-01T00:00:00Z")]), None);
    assert_eq!(
        names(&settled(&RepoLists::open(path), &fetch, 1).await),
        ["bob/b"]
    );
    assert_eq!(names(&settled(&l, &fetch, 1).await), ["bob/b"]);
}

#[tokio::test]
async fn warming_fetches_ahead_of_the_first_request() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    let l = RepoLists::open(temp_file("warm"));
    let fetch = gh.fetch();
    l.warm("github", fetch.clone(), 0);
    for _ in 0..200 {
        if gh.asked() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(gh.asked(), 1);
    assert_eq!(names(&settled(&l, &fetch, 0).await), ["alice/a"]);
    assert_eq!(gh.asked(), 1);
}

#[tokio::test]
async fn it_stops_after_a_bounded_number_of_pages() {
    let gh = Fake::default();
    gh.set(FIRST_PAGE, "[]".into(), Some(MAX_PAGES * 10));
    for n in 2..=MAX_PAGES * 10 {
        gh.set(&page_url(n), "[]".into(), None);
    }
    let l = RepoLists::open(temp_file("bounded"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;
    assert_eq!(gh.asked(), MAX_PAGES);
}

#[tokio::test]
async fn a_failing_first_page_fails_the_request_and_the_next_one_tries_again() {
    let gh = Fake::default();
    let l = RepoLists::open(temp_file("fail"));
    let fetch = gh.fetch();
    let err = l.list("github", fetch.clone(), false, 0).await.unwrap_err();
    assert!(err.to_string().contains("404"), "{err}");
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    assert_eq!(names(&settled(&l, &fetch, 0).await), ["alice/a"]);
}

#[test]
fn the_next_link_is_read_from_the_link_header_and_only_on_api_github_com() {
    let h = r#"<https://api.github.com/user/repos?page=1>; rel="prev", <https://api.github.com/user/repos?page=3>; rel="next", <https://api.github.com/user/repos?page=9>; rel="last""#;
    assert_eq!(next_link(h).as_deref(), Some("/user/repos?page=3"));
    assert_eq!(
        next_link(r#"<https://api.github.com/x?page=1>; rel="prev""#),
        None
    );
    // The token must not follow a link to another host.
    assert_eq!(
        next_link(r#"<https://evil.example.com/x>; rel="next""#),
        None
    );
    assert_eq!(next_link(r#"<http://api.github.com/x>; rel="next""#), None);
}

#[test]
fn the_last_page_number_is_read_from_the_link_header() {
    let h = r#"<https://api.github.com/user/repos?per_page=100&page=2>; rel="next", <https://api.github.com/user/repos?per_page=100&page=16>; rel="last""#;
    assert_eq!(dine::github::last_page(h), Some(16));
    assert_eq!(
        dine::github::last_page(r#"<https://api.github.com/x?page=2>; rel="next""#),
        None
    );
}

#[tokio::test]
async fn a_refresh_replaces_the_list_so_a_renamed_repository_shows_under_its_new_name_only() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("acme/old-name", "2025-01-01T00:00:00Z")]),
        None,
    );
    let l = RepoLists::open(temp_file("renamed"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;

    gh.set(
        FIRST_PAGE,
        json(&[("acme/new-name", "2025-01-01T00:00:00Z")]),
        None,
    );
    // A fresh list is refreshed when asked to.
    let a = l
        .list("github", fetch.clone(), true, MIN_REFRESH_MS)
        .await
        .unwrap();
    assert!(a.loading);
    assert_eq!(
        names(&settled(&l, &fetch, MIN_REFRESH_MS).await),
        ["acme/new-name"]
    );
}

#[tokio::test]
async fn a_repository_missing_from_the_list_is_looked_up_by_name_and_kept() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("acme/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    gh.set(
        "/repos/acme/new-name",
        repo("acme/new-name", "2025-02-01T00:00:00Z"),
        None,
    );
    let l = RepoLists::open(temp_file("lookup"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;

    let r = l
        .lookup("github", fetch.clone(), "acme/new-name")
        .await
        .unwrap();
    assert_eq!(r.name, "acme/new-name");
    assert_eq!(
        names(&settled(&l, &fetch, 1).await),
        ["acme/new-name", "acme/a"]
    );

    let err = l
        .lookup("github", fetch.clone(), "acme/gone")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("404"), "{err}");
}

#[tokio::test]
async fn a_lookup_asks_only_for_a_plain_owner_and_name() {
    let gh = Fake::default();
    let l = RepoLists::open(temp_file("lookup-bad"));
    let fetch = gh.fetch();
    for bad in [
        "acme",
        "acme/a/b",
        "../user",
        "acme/a?x=1",
        "acme/ a",
        "/a",
        "a/",
    ] {
        assert!(
            l.lookup("github", fetch.clone(), bad).await.is_err(),
            "{bad}"
        );
    }
    assert_eq!(gh.asked(), 0);
}

/// Two repositories as GitHub's /user/repos lists them, trimmed: each has
/// its own push time (older than its updated_at and newer than its
/// created_at) and its owner's avatar.
const GITHUB_PAGE: &str = r#"[
  {"id":1,"full_name":"acme/api","private":true,"fork":false,"archived":false,
   "owner":{"login":"acme","type":"Organization","avatar_url":"https://avatars.githubusercontent.com/u/1001?v=4"},
   "created_at":"2023-02-01T10:00:00Z","updated_at":"2026-11-24T09:00:00Z","pushed_at":"2026-11-21T08:30:00Z"},
  {"id":2,"full_name":"octocat/hello","private":false,"fork":true,"archived":false,
   "owner":{"login":"octocat","type":"User","avatar_url":"https://avatars.githubusercontent.com/u/1002?v=4"},
   "created_at":"2020-05-01T10:00:00Z","updated_at":"2026-11-24T09:05:00Z","pushed_at":"2025-07-04T12:00:00Z"}
]"#;

#[tokio::test]
async fn each_repository_keeps_its_own_push_time_and_its_owners_avatar() {
    let gh = Fake::default();
    gh.set(FIRST_PAGE, GITHUB_PAGE.into(), None);
    let l = RepoLists::open(temp_file("fields"));
    let repos = settled(&l, &gh.fetch(), 1_000).await;
    let got: Vec<(&str, &str, &str)> = repos
        .iter()
        .map(|r| (r.name.as_str(), r.pushed.as_str(), r.avatar.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (
                "acme/api",
                "2026-11-21T08:30:00Z",
                "https://avatars.githubusercontent.com/u/1001?v=4"
            ),
            (
                "octocat/hello",
                "2025-07-04T12:00:00Z",
                "https://avatars.githubusercontent.com/u/1002?v=4"
            ),
        ]
    );
}

#[tokio::test]
async fn an_avatar_from_anywhere_but_githubs_avatar_host_is_dropped() {
    let gh = Fake::default();
    let body = GITHUB_PAGE
        .replace(
            "https://avatars.githubusercontent.com/u/1001?v=4",
            "https://tracker.example.com/u/1001",
        )
        .replace(
            "https://avatars.githubusercontent.com/u/1002?v=4",
            "http://avatars.githubusercontent.com/u/1002",
        );
    gh.set(FIRST_PAGE, body, None);
    let l = RepoLists::open(temp_file("badavatar"));
    let repos = settled(&l, &gh.fetch(), 1_000).await;
    assert!(repos.iter().all(|r| r.avatar.is_empty()), "{repos:?}");
}

/// A GitHub App installation's token cannot list `/user/repos`: its list
/// is the repositories it was installed on, `/installation/repositories`,
/// whose answer wraps them in an object.
#[tokio::test]
async fn a_github_app_installation_lists_the_repositories_it_was_installed_on() {
    let gh = Fake::default();
    gh.set(
        "/installation/repositories?per_page=100&page=1",
        format!(
            r#"{{"total_count":2,"repositories":{}}}"#,
            json(&[
                ("octo-org/app", "2025-06-01T00:00:00Z"),
                ("octo-org/docs", "2025-01-01T00:00:00Z"),
            ])
        ),
        None,
    );
    let l = RepoLists::open(temp_file("installation"));
    let fetch = dine::github::for_installation(gh.fetch());
    let repos = settled(&l, &fetch, 1_000).await;
    assert_eq!(names(&repos), ["octo-org/app", "octo-org/docs"]);
    assert!(
        gh.asked
            .lock()
            .unwrap()
            .iter()
            .all(|u| u.starts_with("/installation/repositories?")),
        "{:?}",
        gh.asked.lock().unwrap()
    );
}

/// Three pages, each with an ETag.
fn three_tagged_pages(gh: &Fake) {
    gh.set_tagged(
        FIRST_PAGE,
        json(&[("alice/a", "2025-03-01T00:00:00Z")]),
        Some(3),
        "\"p1\"",
    );
    gh.set_tagged(
        &page_url(2),
        json(&[("alice/b", "2025-02-01T00:00:00Z")]),
        None,
        "\"p2\"",
    );
    gh.set_tagged(
        &page_url(3),
        json(&[("alice/c", "2025-01-01T00:00:00Z")]),
        None,
        "\"p3\"",
    );
}

/// Refreshing a list that did not change costs nothing of the token's
/// hourly limit: each page is asked with its ETag and GitHub answers 304.
#[tokio::test]
async fn a_refresh_asks_each_page_with_its_etag_and_an_unchanged_page_keeps_its_repositories() {
    let gh = Fake::default();
    three_tagged_pages(&gh);
    let l = RepoLists::open(temp_file("etags"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;
    assert!(gh.etags_asked().iter().all(|(_, e)| e.is_none()));

    // Only the first page changed.
    gh.set_tagged(
        FIRST_PAGE,
        json(&[("alice/new", "2025-04-01T00:00:00Z")]),
        Some(3),
        "\"p1-new\"",
    );
    let later = STALE_MS + 1;
    l.list("github", fetch.clone(), false, later).await.unwrap();
    assert_eq!(
        names(&settled(&l, &fetch, later).await),
        ["alice/new", "alice/b", "alice/c"],
        "a 304 page keeps what it held; the changed page drops alice/a"
    );
    let again: Vec<Asked> = gh.etags_asked().split_off(3);
    let mut again_sorted = again.clone();
    again_sorted.sort();
    assert_eq!(
        again_sorted,
        [
            (FIRST_PAGE.into(), Some("\"p1\"".into())),
            (page_url(2), Some("\"p2\"".into())),
            (page_url(3), Some("\"p3\"".into())),
        ]
    );
}

/// dined restarts on every update: the ETags are kept with the list, so the
/// first refresh after a restart is as cheap as any other.
#[tokio::test]
async fn the_etags_survive_a_restart() {
    let path = temp_file("etags-disk");
    let gh = Fake::default();
    three_tagged_pages(&gh);
    let fetch = gh.fetch();
    settled(&RepoLists::open(path.clone()), &fetch, 0).await;
    let l = RepoLists::open(path);
    l.list("github", fetch.clone(), true, STALE_MS + 1)
        .await
        .unwrap();
    assert_eq!(
        names(&settled(&l, &fetch, STALE_MS + 1).await),
        ["alice/a", "alice/b", "alice/c"]
    );
    let after: Vec<Option<String>> = gh
        .etags_asked()
        .split_off(3)
        .into_iter()
        .map(|(_, e)| e)
        .collect();
    assert_eq!(after.len(), 3);
    assert!(after.iter().all(Option::is_some), "{after:?}");
}

/// The New agent screen asks for a refresh every time it opens: refreshes
/// asked close together reach GitHub once.
#[tokio::test]
async fn refreshes_asked_close_together_reach_github_once() {
    let gh = Fake::default();
    gh.set(
        FIRST_PAGE,
        json(&[("alice/a", "2025-01-01T00:00:00Z")]),
        None,
    );
    let l = RepoLists::open(temp_file("refresh-often"));
    let fetch = gh.fetch();
    settled(&l, &fetch, 0).await;
    assert_eq!(gh.asked(), 1);
    for now in [1, 1_000, MIN_REFRESH_MS - 1] {
        l.list("github", fetch.clone(), true, now).await.unwrap();
        settled(&l, &fetch, now).await;
    }
    assert_eq!(gh.asked(), 1);
    l.list("github", fetch.clone(), true, MIN_REFRESH_MS)
        .await
        .unwrap();
    settled(&l, &fetch, MIN_REFRESH_MS).await;
    assert_eq!(gh.asked(), 2);
}
