//! The GitHub section's feed, against recorded GraphQL answers for the
//! placeholder account octocat.

use dine::pulls::{FRESH_MS, LOW_REMAINING, Post, Pulls, Rate, Reply};
use dine_proto::pulls::{Checks, Head, Item, Kind, Mergeable, Reason, Review};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/github/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn ms(t: &str) -> u64 {
    t.parse::<jiff::Timestamp>().unwrap().as_millisecond() as u64
}

/// Which recorded answer a query gets, by what it asks.
fn answer_for(body: &serde_json::Value) -> &'static str {
    let vars = &body["variables"];
    if vars.get("number").is_some() {
        return "pull";
    }
    if vars.get("o0").is_some() {
        return "heads";
    }
    let q = vars["q"].as_str().unwrap();
    for (word, name) in [
        ("author:@me", "authored"),
        ("review-requested:@me", "review"),
        ("mentions:@me", "mentioned"),
        ("assignee:@me", "assigned"),
    ] {
        if q.contains(word) {
            return name;
        }
    }
    panic!("unexpected search {q}")
}

/// A fake GitHub answering the fixtures, with the rate-limit headers and
/// status set on it; records what was asked.
#[derive(Clone)]
struct Fake {
    asked: Arc<Mutex<Vec<String>>>,
    status: Arc<Mutex<u16>>,
    rate: Arc<Mutex<Rate>>,
    /// Answers that replace a fixture's.
    instead: Arc<Mutex<std::collections::HashMap<String, String>>>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            asked: Arc::default(),
            status: Arc::new(Mutex::new(200)),
            rate: Arc::default(),
            instead: Arc::default(),
        }
    }
    fn post(&self) -> Post {
        let me = self.clone();
        Arc::new(move |body: serde_json::Value| {
            let me = me.clone();
            Box::pin(async move {
                let name = answer_for(&body);
                me.asked.lock().unwrap().push(name.to_string());
                Ok(Reply {
                    status: *me.status.lock().unwrap(),
                    body: me
                        .instead
                        .lock()
                        .unwrap()
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| fixture(name)),
                    rate: me.rate.lock().unwrap().clone(),
                })
            })
        })
    }
    fn asked(&self) -> Vec<String> {
        let mut a = self.asked.lock().unwrap().clone();
        a.sort();
        a
    }
}

fn heads() -> BTreeSet<Head> {
    [
        ("acme/gadget", "agent/bump-parser"),
        ("acme/widget", "fix/flaky-test"),
    ]
    .into_iter()
    .map(|(repo, branch)| Head {
        repo: repo.into(),
        branch: branch.into(),
    })
    .collect()
}

fn keys(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|i| format!("{}#{}", i.repo, i.number))
        .collect()
}

fn find<'a>(items: &'a [Item], key: &str) -> &'a Item {
    items
        .iter()
        .find(|i| format!("{}#{}", i.repo, i.number) == key)
        .unwrap_or_else(|| panic!("{key} not listed"))
}

fn temp_file() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("dine-pulls-{}-{n}.json", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

fn store() -> Pulls {
    Pulls::open(temp_file())
}

/// The first fetch is when dine started watching: activity before it is not new.
const FIRST: &str = "2026-11-20T00:00:00Z";

#[tokio::test]
async fn sorts_what_needs_you_your_prs_and_agents_prs() {
    let gh = Fake::new();
    let pulls = store();
    let a = pulls
        .feed("github", "github", gh.post(), heads(), false, ms(FIRST))
        .await;
    assert_eq!(a.login, "octocat");
    assert_eq!(a.error, None);
    assert_eq!(
        gh.asked(),
        ["assigned", "authored", "heads", "mentioned", "review"]
    );

    // Most recent activity first; one row per item, its reasons together.
    assert_eq!(
        keys(&a.needs),
        [
            "acme/widget#7",
            "acme/widget#30",
            "acme/widget#12",
            "octocat/dotfiles#1",
            "acme/widget#40",
            "acme/gadget#2",
        ]
    );
    let own = find(&a.needs, "acme/widget#7");
    assert_eq!(
        own.reasons,
        [
            Reason::ChangesRequested,
            Reason::ChecksFailing,
            Reason::NewComments
        ]
    );
    // Two unresolved threads someone else wrote in after the first look;
    // octocat's own reply and the resolved thread do not count.
    assert_eq!(own.new_comments, 2);
    assert_eq!(
        find(&a.needs, "octocat/dotfiles#1").reasons,
        [Reason::Conflicts]
    );
    assert_eq!(
        find(&a.needs, "acme/widget#30").reasons,
        [Reason::Mentioned]
    );
    assert_eq!(find(&a.needs, "acme/widget#30").kind, Kind::Issue);
    assert_eq!(find(&a.needs, "acme/widget#40").reasons, [Reason::Assigned]);
    // A review request stays until it is done, new or not.
    assert!(find(&a.needs, "acme/widget#12").fresh);
    assert!(!find(&a.needs, "acme/gadget#2").fresh);
    assert_eq!(
        find(&a.needs, "acme/gadget#2").reasons,
        [Reason::ReviewRequested]
    );
    // Not listed: a mention only octocat answered, an assignment older than
    // the first look, and a draft whose checks fail and that conflicts.
    for quiet in ["acme/gadget#31", "acme/widget#41", "acme/widget#9"] {
        assert!(!keys(&a.needs).contains(&quiet.to_string()), "{quiet}");
    }

    assert_eq!(
        keys(&a.mine),
        [
            "acme/widget#7",
            "octocat/dotfiles#1",
            "acme/gadget#3",
            "acme/widget#9"
        ]
    );
    let gadget = find(&a.mine, "acme/gadget#3");
    assert_eq!(
        (gadget.checks, gadget.review, gadget.mergeable, gadget.draft),
        (Checks::Pass, Review::Approved, Mergeable::Mergeable, false)
    );
    let draft = find(&a.mine, "acme/widget#9");
    assert_eq!(
        (draft.checks, draft.mergeable, draft.draft),
        (Checks::Fail, Mergeable::Conflicting, true)
    );
    assert_eq!(find(&a.needs, "acme/widget#12").checks, Checks::Pending);

    // On an agent's branch: one octocat opened, and one someone else did,
    // found by its branch.
    assert_eq!(keys(&a.agents), ["acme/widget#15", "acme/gadget#3"]);
    assert_eq!(
        find(&a.agents, "acme/widget#15").head,
        Some(Head {
            repo: "acme/widget".into(),
            branch: "fix/flaky-test".into()
        })
    );
}

#[tokio::test]
async fn opening_an_item_makes_its_activity_so_far_old() {
    let gh = Fake::new();
    let pulls = store();
    pulls
        .feed("github", "github", gh.post(), heads(), false, ms(FIRST))
        .await;
    pulls.seen("github", "acme/widget", 7, ms("2026-11-23T11:15:00Z"));
    pulls.seen("github", "acme/widget", 30, ms("2026-11-23T11:15:00Z"));
    pulls.seen("github", "acme/widget", 12, ms("2026-11-23T11:15:00Z"));
    let a = pulls
        .feed(
            "github",
            "github",
            gh.post(),
            heads(),
            false,
            ms(FIRST) + 1000,
        )
        .await;
    // Only the thread written in before it was opened is no longer new; the
    // PR conversation's later comment keeps it fresh.
    let own = find(&a.needs, "acme/widget#7");
    assert_eq!(own.new_comments, 0);
    assert_eq!(
        own.reasons,
        [Reason::ChangesRequested, Reason::ChecksFailing]
    );
    assert!(own.fresh);
    // A mention seen leaves the list; a review request stays, not new.
    assert!(!keys(&a.needs).contains(&"acme/widget#30".to_string()));
    assert!(!find(&a.needs, "acme/widget#12").fresh);
    // Nothing was asked again: the answer is a few seconds old.
    assert_eq!(gh.asked().len(), 5);
}

#[tokio::test]
async fn answers_from_what_it_knows_and_refreshes_behind_it_after_a_minute() {
    let gh = Fake::new();
    let pulls = store();
    let t = ms(FIRST);
    pulls
        .feed("github", "github", gh.post(), heads(), false, t)
        .await;
    pulls
        .feed(
            "github",
            "github",
            gh.post(),
            heads(),
            false,
            t + FRESH_MS - 1,
        )
        .await;
    assert_eq!(gh.asked().len(), 5, "asked again within a minute");
    let a = pulls
        .feed("github", "github", gh.post(), heads(), false, t + FRESH_MS)
        .await;
    assert_eq!(a.fetched_ms, t, "answered with the known feed at once");
    for _ in 0..200 {
        if gh.asked().len() == 10 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(gh.asked().len(), 10, "refreshed behind the answer");
}

#[tokio::test]
async fn a_low_rate_limit_holds_fetches_until_github_resets_it() {
    let gh = Fake::new();
    let reset = ms(FIRST) / 1000 + 1800;
    *gh.rate.lock().unwrap() = Rate {
        remaining: Some(LOW_REMAINING - 1),
        reset: Some(reset),
        retry_after: None,
    };
    let pulls = store();
    let a = pulls
        .feed("github", "github", gh.post(), heads(), false, ms(FIRST))
        .await;
    assert_eq!(a.limited_until, Some(reset));
    assert_eq!(keys(&a.mine).len(), 4, "this answer is still used");
    let later = ms(FIRST) + 10 * FRESH_MS;
    let a = pulls
        .feed("github", "github", gh.post(), heads(), true, later)
        .await;
    assert_eq!(gh.asked().len(), 5, "not asked while limited");
    assert_eq!(a.limited_until, Some(reset));
}

#[tokio::test]
async fn a_refused_token_or_a_secondary_limit_says_so_and_waits() {
    let gh = Fake::new();
    *gh.status.lock().unwrap() = 401;
    let pulls = store();
    let a = pulls
        .feed("github", "github", gh.post(), heads(), false, ms(FIRST))
        .await;
    assert_eq!(a.error.as_deref(), Some("GitHub refused the stored token"));
    assert!(a.needs.is_empty());

    let gh = Fake::new();
    *gh.status.lock().unwrap() = 403;
    *gh.rate.lock().unwrap() = Rate {
        remaining: Some(4000),
        reset: None,
        retry_after: Some(120),
    };
    let pulls = store();
    let now = ms(FIRST);
    let a = pulls
        .feed("github", "github", gh.post(), heads(), false, now)
        .await;
    assert_eq!(a.limited_until, Some(now / 1000 + 120));
    assert!(a.error.unwrap().contains("limiting"));
}

#[tokio::test]
async fn what_it_knew_survives_a_restart() {
    let gh = Fake::new();
    let path = temp_file();
    let t = ms(FIRST);
    Pulls::open(path.clone())
        .feed("github", "github", gh.post(), heads(), false, t)
        .await;
    let again = Pulls::open(path);
    let a = again
        .feed("github", "github", gh.post(), heads(), false, t + 1000)
        .await;
    assert_eq!(gh.asked().len(), 5, "answered from disk");
    assert_eq!(keys(&a.mine).len(), 4);
}

#[tokio::test]
async fn a_pull_request_in_full() {
    let gh = Fake::new();
    let pulls = store();
    let p = pulls
        .pull(gh.post(), "acme/widget", 7, ms(FIRST))
        .await
        .unwrap();
    assert_eq!(p.item.title, "Add retry to uploads");
    assert_eq!(p.state, "open");
    assert_eq!(p.base, "main");
    assert_eq!(
        p.item.head,
        Some(Head {
            repo: "octocat/widget".into(),
            branch: "retry-uploads".into()
        })
    );
    assert_eq!(
        p.clone_url.as_deref(),
        Some("https://github.com/octocat/widget")
    );
    let checks: Vec<(&str, Checks)> = p
        .checks
        .iter()
        .map(|c| (c.name.as_str(), c.state))
        .collect();
    assert_eq!(
        checks,
        [
            ("test", Checks::Fail),
            ("e2e", Checks::Pending),
            ("ci/legacy", Checks::Pending),
            ("lint", Checks::Pass),
            ("docs", Checks::None),
        ],
        "failing first, then running, then passed, then skipped"
    );
    assert_eq!(p.reviews.len(), 2);
    assert_eq!(p.reviews[0].state, Review::ChangesRequested);
    assert_eq!(p.threads.len(), 2);
    assert!(!p.threads[0].resolved);
    assert_eq!(p.threads[0].path, "src/upload.rs");
    assert_eq!(p.threads[0].line, Some(42));
    assert_eq!(p.threads[1].comments.len(), 2);
    assert_eq!(p.comments[0].author, "hubot");
}

#[tokio::test]
async fn new_activity_that_needs_you_is_announced_once() {
    let gh = Fake::new();
    let pulls = store();
    let mut news = pulls.news();
    let t = ms(FIRST);
    pulls
        .feed("github", "github", gh.post(), heads(), false, t)
        .await;
    // The first look is the baseline: nothing in it is news.
    assert!(news.try_recv().is_err());

    // A new review request arrives.
    let mut review: serde_json::Value = serde_json::from_str(&fixture("review")).unwrap();
    let mut fresh = review["data"]["search"]["nodes"][0].clone();
    fresh["number"] = 50.into();
    fresh["updatedAt"] = "2026-11-24T09:00:00Z".into();
    review["data"]["search"]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(fresh);
    gh.instead
        .lock()
        .unwrap()
        .insert("review".into(), review.to_string());
    pulls
        .feed("github", "github", gh.post(), heads(), false, t + FRESH_MS)
        .await;
    let n = tokio::time::timeout(std::time::Duration::from_secs(2), news.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((n.cred.as_str(), n.login.as_str()), ("github", "octocat"));
    assert_eq!(keys(&n.items), ["acme/widget#50"]);

    // The same answer again is not news.
    pulls
        .feed(
            "github",
            "github",
            gh.post(),
            heads(),
            false,
            t + 2 * FRESH_MS,
        )
        .await;
    for _ in 0..200 {
        if gh.asked().len() == 15 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(news.try_recv().is_err());
}
