//! The GitHub section's feed: what needs the person, their open pull
//! requests, and the ones on agents' branches, asked of GitHub's GraphQL API
//! with a stored token that never leaves the machine.
//!
//! One combined query times out at GitHub (its 10 s limit) on an active
//! account, so each search is its own query, all sent at once. GraphQL
//! answers carry no ETag, so there is no conditional request to make;
//! instead a feed is reused for a minute, and the rate-limit headers hold
//! the next fetch when the hour's budget runs low or GitHub asks to wait.
//!
//! What GitHub answered is kept as it came (in memory and on disk), and the
//! lists are worked out from it on every request, so opening an item here
//! changes what is new at once, without asking GitHub again.

use dine_proto::pulls::{
    Account, Check, Checks, Comment, Head, Item, Kind, Mergeable, Pull, Reason, Review, ReviewInfo,
    Thread,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// A feed this young is answered as it is.
pub const FRESH_MS: u64 = 60_000;
/// An asked-for refresh waits this long after the last fetch.
const MIN_REFRESH_MS: u64 = 10_000;
/// Below this many points left in the hour, fetches wait for the reset,
/// leaving the rest for the person's own tools. A fetch costs about 10.
pub const LOW_REMAINING: u64 = 250;
/// Agents' branches looked up by name, at most.
const MAX_HEADS: usize = 20;
/// The longest a failing fetch waits before the next try.
const MAX_BACKOFF_MS: u64 = 15 * 60_000;
/// Times an item was opened, forgotten after this long.
const SEEN_KEEP_MS: u64 = 180 * 24 * 3600 * 1000;
/// GitHub's avatar host: the web app's content security policy lets
/// pictures load from it and nowhere else.
const AVATAR_HOST: &str = "https://avatars.githubusercontent.com/";

/// What GitHub's rate-limit headers said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rate {
    pub remaining: Option<u64>,
    /// Unix seconds.
    pub reset: Option<u64>,
    /// Seconds.
    pub retry_after: Option<u64>,
}

/// One answer from GitHub, whatever its status.
pub struct Reply {
    pub status: u16,
    pub body: String,
    pub rate: Rate,
}

/// Sends one GraphQL request body (`query` and `variables`).
pub type Post =
    Arc<dyn Fn(Value) -> Pin<Box<dyn Future<Output = anyhow::Result<Reply>> + Send>> + Send + Sync>;

/// Posts with credential `cred`'s `token`, through dine's one GitHub client,
/// counted under `source`.
pub fn poster(
    gh: crate::github_api::Client,
    source: crate::github_api::Source,
    cred: String,
    token: String,
) -> Post {
    Arc::new(move |body: Value| {
        let (gh, cred, token) = (gh.clone(), cred.clone(), token.clone());
        Box::pin(async move {
            let r = gh.graphql(source, &cred, &token, &body).await?;
            Ok(Reply {
                status: r.status,
                rate: Rate {
                    remaining: r.rate.remaining,
                    reset: r.rate.reset,
                    retry_after: r.rate.retry_after,
                },
                body: r.body,
            })
        })
    })
}

// ---- Queries ----

const LOGIN: &str = "author { login } createdAt";
const OWNER: &str = "repository { nameWithOwner owner { avatarUrl } }";

/// A pull request's fields; with `threads`, its unresolved review threads
/// too (the costly part, asked only of the person's own).
fn pr_fields(threads: bool) -> String {
    let threads = if threads {
        format!(
            "reviewThreads(last: 20) {{ nodes {{ isResolved comments(last: 1) {{ nodes {{ {LOGIN} }} }} }} }}"
        )
    } else {
        String::new()
    };
    format!(
        "number title url createdAt updatedAt isDraft mergeable reviewDecision headRefName \
         author {{ login }} {OWNER} headRepository {{ nameWithOwner }} \
         commits(last: 1) {{ nodes {{ commit {{ statusCheckRollup {{ state }} }} }} }} \
         comments(last: 1) {{ nodes {{ {LOGIN} }} }} {threads}"
    )
}

fn search_query(threads: bool) -> String {
    format!(
        "query($q: String!, $n: Int!) {{ viewer {{ login avatarUrl }} \
         search(query: $q, type: ISSUE, first: $n) {{ nodes {{ __typename \
         ... on PullRequest {{ {pr} }} \
         ... on Issue {{ number title url createdAt updatedAt author {{ login }} {OWNER} \
         comments(last: 1) {{ nodes {{ {LOGIN} }} }} }} }} }} }}",
        pr = pr_fields(threads)
    )
}

/// The searches, by what each finds.
const SEARCHES: [(List, &str, u32, bool); 4] = [
    (
        List::Authored,
        "is:open is:pr archived:false author:@me sort:updated-desc",
        25,
        true,
    ),
    (
        List::Review,
        "is:open is:pr archived:false review-requested:@me sort:updated-desc",
        20,
        false,
    ),
    (
        List::Mentioned,
        "is:open archived:false mentions:@me sort:updated-desc",
        20,
        false,
    ),
    (
        List::Assigned,
        "is:open archived:false assignee:@me sort:updated-desc",
        20,
        false,
    ),
];

/// Open pull requests from each of `heads`, as variables, never pasted
/// into the query text.
fn heads_query(heads: &[&Head]) -> Option<Value> {
    if heads.is_empty() {
        return None;
    }
    let mut decl = vec![];
    let mut body = vec![];
    let mut vars = serde_json::Map::new();
    for (i, h) in heads.iter().enumerate() {
        let (owner, name) = h.repo.split_once('/')?;
        decl.push(format!("$o{i}: String!, $n{i}: String!, $b{i}: String!"));
        body.push(format!(
            "h{i}: repository(owner: $o{i}, name: $n{i}) {{ pullRequests(headRefName: $b{i}, states: OPEN, first: 3) {{ nodes {{ __typename {} }} }} }}",
            pr_fields(false)
        ));
        vars.insert(format!("o{i}"), owner.into());
        vars.insert(format!("n{i}"), name.into());
        vars.insert(format!("b{i}"), h.branch.clone().into());
    }
    Some(json!({
        "query": format!("query({}) {{ viewer {{ login avatarUrl }} {} }}", decl.join(", "), body.join(" ")),
        "variables": vars,
    }))
}

const PULL_QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) { \
  repository(owner: $owner, name: $name) { pullRequest(number: $number) { \
    number title url state body createdAt updatedAt isDraft mergeable reviewDecision \
    headRefName baseRefName additions deletions changedFiles \
    author { login } repository { nameWithOwner owner { avatarUrl } } \
    headRepository { nameWithOwner } \
    commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 50) { nodes { \
      __typename \
      ... on CheckRun { name status conclusion detailsUrl } \
      ... on StatusContext { context state targetUrl } } } } } } } \
    reviews(last: 20) { nodes { author { login } state body submittedAt } } \
    reviewThreads(last: 30) { nodes { isResolved isOutdated path line \
      comments(first: 20) { nodes { author { login } body createdAt url } } } } \
    comments(last: 20) { nodes { author { login } body createdAt url } } } } }";

// ---- GitHub's answers ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum List {
    Authored,
    Review,
    Heads,
    Mentioned,
    Assigned,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Login {
    #[serde(default)]
    login: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Conn<T> {
    #[serde(default = "Vec::new")]
    nodes: Vec<Option<T>>,
}

impl<T> Default for Conn<T> {
    fn default() -> Self {
        Conn { nodes: vec![] }
    }
}

impl<T> Conn<T> {
    fn iter(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.nodes.iter().flatten()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    #[serde(default)]
    author: Option<Login>,
    #[serde(default)]
    created_at: String,
}

impl Event {
    fn who(&self) -> &str {
        self.author.as_ref().map(|a| a.login.as_str()).unwrap_or("")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawThread {
    is_resolved: bool,
    #[serde(default)]
    comments: Conn<Event>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repo {
    name_with_owner: String,
    #[serde(default)]
    owner: Option<AvatarOf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AvatarOf {
    #[serde(default)]
    avatar_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Rollup {
    state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitNode {
    commit: CommitOf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitOf {
    #[serde(default)]
    status_check_rollup: Option<Rollup>,
}

/// A pull request or issue as a search found it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    #[serde(rename = "__typename")]
    typename: String,
    number: u64,
    title: String,
    url: String,
    created_at: String,
    updated_at: String,
    #[serde(default)]
    author: Option<Login>,
    repository: Repo,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    head_ref_name: Option<String>,
    #[serde(default)]
    head_repository: Option<Repo>,
    #[serde(default)]
    commits: Conn<CommitNode>,
    #[serde(default)]
    comments: Conn<Event>,
    /// Absent when not asked (others' pull requests, issues).
    #[serde(default)]
    review_threads: Option<Conn<RawThread>>,
}

impl Node {
    fn key(&self) -> String {
        key(&self.repository.name_with_owner, self.number)
    }
    fn author(&self) -> &str {
        self.author.as_ref().map(|a| a.login.as_str()).unwrap_or("")
    }
    fn head(&self) -> Option<Head> {
        Some(Head {
            repo: self.head_repository.as_ref()?.name_with_owner.clone(),
            branch: self.head_ref_name.clone()?,
        })
    }
}

fn key(repo: &str, number: u64) -> String {
    format!("{repo}#{number}")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Fetched {
    login: String,
    avatar: String,
    /// Each list's nodes, in GitHub's order.
    lists: BTreeMap<List, Vec<Node>>,
}

fn ms_of(t: &str) -> u64 {
    t.parse::<jiff::Timestamp>()
        .map(|t| t.as_millisecond().max(0) as u64)
        .unwrap_or(0)
}

fn avatar(url: Option<&str>) -> String {
    url.filter(|u| u.starts_with(AVATAR_HOST))
        .unwrap_or_default()
        .to_string()
}

fn checks_of(state: &str) -> Checks {
    match state {
        "SUCCESS" => Checks::Pass,
        "FAILURE" | "ERROR" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => {
            Checks::Fail
        }
        "PENDING" | "EXPECTED" | "QUEUED" | "IN_PROGRESS" | "WAITING" | "REQUESTED" => {
            Checks::Pending
        }
        _ => Checks::None,
    }
}

fn review_of(state: Option<&str>) -> Review {
    match state {
        Some("APPROVED") => Review::Approved,
        Some("CHANGES_REQUESTED") => Review::ChangesRequested,
        Some("REVIEW_REQUIRED") => Review::Required,
        _ => Review::None,
    }
}

fn mergeable_of(state: Option<&str>) -> Mergeable {
    match state {
        Some("MERGEABLE") => Mergeable::Mergeable,
        Some("CONFLICTING") => Mergeable::Conflicting,
        _ => Mergeable::Unknown,
    }
}

// ---- What is new ----

/// When the person last looked at each item, kept per credential.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Seen {
    /// The first fetch: activity before it is not new.
    baseline_ms: u64,
    at: BTreeMap<String, u64>,
}

impl Seen {
    fn of(&self, key: &str) -> u64 {
        self.at.get(key).copied().unwrap_or(0).max(self.baseline_ms)
    }
}

/// Unresolved review threads whose last word is someone else's, after `since`.
fn new_threads(n: &Node, login: &str, since: u64) -> u32 {
    let Some(threads) = &n.review_threads else {
        return 0;
    };
    threads
        .iter()
        .filter(|t| !t.is_resolved)
        .filter_map(|t| t.comments.iter().next_back())
        .filter(|c| c.who() != login && ms_of(&c.created_at) > since)
        .count() as u32
}

/// Someone else did something after `since` and after the person's own
/// last word: opened it, commented, or wrote in a review thread.
fn fresh(n: &Node, login: &str, since: u64) -> bool {
    let mut events: Vec<(&str, u64)> = vec![(n.author(), ms_of(&n.created_at))];
    events.extend(n.comments.iter().map(|c| (c.who(), ms_of(&c.created_at))));
    if let Some(threads) = &n.review_threads {
        events.extend(
            threads
                .iter()
                .flat_map(|t| t.comments.iter())
                .map(|c| (c.who(), ms_of(&c.created_at))),
        );
    }
    let mine = events
        .iter()
        .filter(|(who, _)| *who == login)
        .map(|(_, at)| *at)
        .max()
        .unwrap_or(0);
    let since = since.max(mine);
    events.iter().any(|(who, at)| *who != login && *at > since)
}

fn item(n: &Node, login: &str, seen: &Seen) -> Item {
    let since = seen.of(&n.key());
    let pull = n.typename == "PullRequest";
    Item {
        kind: if pull { Kind::Pull } else { Kind::Issue },
        repo: n.repository.name_with_owner.clone(),
        number: n.number,
        title: n.title.clone(),
        url: n.url.clone(),
        author: n.author().to_string(),
        avatar: avatar(n.repository.owner.as_ref().map(|o| o.avatar_url.as_str())),
        updated: n.updated_at.clone(),
        draft: n.is_draft,
        checks: n
            .commits
            .iter()
            .next_back()
            .and_then(|c| c.commit.status_check_rollup.as_ref())
            .map(|r| checks_of(&r.state))
            .unwrap_or_default(),
        review: review_of(n.review_decision.as_deref()),
        mergeable: mergeable_of(n.mergeable.as_deref()),
        head: n.head(),
        reasons: vec![],
        fresh: fresh(n, login, since),
        new_comments: new_threads(n, login, since),
    }
}

/// Why `n`, found by `list`, needs the person, if it does.
fn reasons(list: List, n: &Node, it: &Item, login: &str, since: u64) -> Vec<Reason> {
    let mine = n.author() == login;
    match list {
        List::Review => vec![Reason::ReviewRequested],
        List::Authored => {
            let mut r = vec![];
            if it.review == Review::ChangesRequested {
                r.push(Reason::ChangesRequested);
            }
            // A draft is still being worked on: red checks and conflicts are expected.
            if !it.draft && it.checks == Checks::Fail {
                r.push(Reason::ChecksFailing);
            }
            if !it.draft && it.mergeable == Mergeable::Conflicting {
                r.push(Reason::Conflicts);
            }
            if new_threads(n, login, since) > 0 {
                r.push(Reason::NewComments);
            }
            r
        }
        // The person's own items are covered by Authored.
        List::Mentioned if !mine && it.fresh => vec![Reason::Mentioned],
        List::Assigned if !mine && it.fresh => vec![Reason::Assigned],
        _ => vec![],
    }
}

/// The three lists from what GitHub answered.
fn classify(f: &Fetched, heads: &BTreeSet<Head>, seen: &Seen) -> [Vec<Item>; 3] {
    let login = f.login.as_str();
    let mut by_key: HashMap<String, Item> = HashMap::new();
    let mut needs: BTreeMap<String, BTreeSet<Reason>> = BTreeMap::new();
    // Lists in order, so the richest answer (the person's own, with its
    // threads) is the one kept for an item found twice.
    for (list, nodes) in &f.lists {
        for n in nodes {
            let k = n.key();
            let it = by_key
                .entry(k.clone())
                .or_insert_with(|| item(n, login, seen))
                .clone();
            let r = reasons(*list, n, &it, login, seen.of(&k));
            // A review request is new when anything changed since it was looked at.
            if *list == List::Review && ms_of(&n.updated_at) > seen.of(&k) {
                by_key.get_mut(&k).unwrap().fresh = true;
            }
            if !r.is_empty() {
                needs.entry(k).or_default().extend(r);
            }
        }
    }
    let sorted = |mut v: Vec<Item>| {
        v.sort_by(|a, b| {
            b.updated
                .cmp(&a.updated)
                .then_with(|| key(&a.repo, a.number).cmp(&key(&b.repo, b.number)))
        });
        v
    };
    let need = sorted(
        needs
            .into_iter()
            .map(|(k, r)| Item {
                reasons: r.into_iter().collect(),
                ..by_key[&k].clone()
            })
            .collect(),
    );
    let authored: BTreeSet<String> = f
        .lists
        .get(&List::Authored)
        .into_iter()
        .flatten()
        .map(Node::key)
        .collect();
    let mine = sorted(authored.iter().map(|k| by_key[k].clone()).collect());
    let agents = sorted(
        by_key
            .values()
            .filter(|i| i.kind == Kind::Pull && i.head.as_ref().is_some_and(|h| heads.contains(h)))
            .cloned()
            .collect(),
    );
    [need, mine, agents]
}

// ---- Asking GitHub ----

enum Failure {
    Refused,
    Limited { until: u64, why: String },
    Other(String),
}

impl Failure {
    fn message(&self) -> String {
        match self {
            Failure::Refused => "GitHub refused the stored token".into(),
            Failure::Limited { why, .. } => why.clone(),
            Failure::Other(m) => m.clone(),
        }
    }
}

/// The `data` of a reply, or why there is none. Also says until when the
/// rate limit holds further fetches, even for a good answer.
fn read(r: Reply, now_s: u64) -> (Result<Value, Failure>, Option<u64>) {
    let reset_or_minute = r.rate.reset.unwrap_or(now_s + 60);
    let limited = |why: &str| Failure::Limited {
        until: match r.rate.retry_after {
            Some(s) => now_s + s,
            None if r.rate.remaining == Some(0) => reset_or_minute,
            None => now_s + 60,
        },
        why: why.into(),
    };
    let low = r
        .rate
        .remaining
        .filter(|n| *n < LOW_REMAINING)
        .map(|_| reset_or_minute);
    let body: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    let rate_limited_error = body["errors"]
        .as_array()
        .is_some_and(|e| e.iter().any(|e| e["type"] == "RATE_LIMITED"));
    let result = match r.status {
        401 => Err(Failure::Refused),
        403 | 429 => Err(limited("GitHub is limiting requests; trying again later")),
        200 if rate_limited_error => Err(limited(
            "GitHub's hourly limit is used up; trying again after it resets",
        )),
        200 if body["data"].is_object() => Ok(body["data"].clone()),
        200 => Err(Failure::Other(
            body["errors"][0]["message"]
                .as_str()
                .map(|m| format!("GitHub answered: {m}"))
                .unwrap_or_else(|| "GitHub's answer could not be read".into()),
        )),
        n => Err(Failure::Other(format!("GitHub answered {n}"))),
    };
    let held = match &result {
        Err(Failure::Limited { until, .. }) => Some(*until),
        _ => low,
    };
    (result, held)
}

fn nodes(v: &Value) -> Vec<Node> {
    v["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| serde_json::from_value(n.clone()).ok())
        .collect()
}

struct Outcome {
    fetched: Result<Fetched, Failure>,
    held: Option<u64>,
}

async fn fetch(post: &Post, heads: &BTreeSet<Head>, now_ms: u64) -> Outcome {
    let now_s = now_ms / 1000;
    let mut asks: Vec<(List, Value)> = SEARCHES
        .iter()
        .map(|(list, q, n, threads)| {
            (
                *list,
                json!({ "query": search_query(*threads), "variables": { "q": q, "n": n } }),
            )
        })
        .collect();
    let heads: Vec<&Head> = heads.iter().take(MAX_HEADS).collect();
    if let Some(q) = heads_query(&heads) {
        asks.push((List::Heads, q));
    }
    let mut running = tokio::task::JoinSet::new();
    for (list, body) in asks {
        let post = post.clone();
        running.spawn(async move { (list, post(body).await) });
    }
    let mut f = Fetched::default();
    let mut held = None;
    let mut failed = None;
    while let Some(done) = running.join_next().await {
        let (list, reply) = match done {
            Ok(x) => x,
            Err(e) => {
                failed.get_or_insert(Failure::Other(e.to_string()));
                continue;
            }
        };
        let reply = match reply {
            Ok(r) => r,
            Err(e) => {
                failed.get_or_insert(Failure::Other(format!("GitHub could not be reached: {e}")));
                continue;
            }
        };
        let (data, h) = read(reply, now_s);
        held = held.max(h);
        let data = match data {
            Ok(d) => d,
            Err(e) => {
                // A refused token says more than a limit, which says more than anything else.
                let rank = |f: &Failure| match f {
                    Failure::Refused => 0,
                    Failure::Limited { .. } => 1,
                    Failure::Other(_) => 2,
                };
                if failed.as_ref().is_none_or(|old| rank(&e) < rank(old)) {
                    failed = Some(e);
                }
                continue;
            }
        };
        f.login = data["viewer"]["login"].as_str().unwrap_or_default().into();
        f.avatar = avatar(data["viewer"]["avatarUrl"].as_str());
        let found = match list {
            List::Heads => (0..heads.len())
                .flat_map(|i| nodes(&data[format!("h{i}")]["pullRequests"]))
                .collect(),
            _ => nodes(&data["search"]),
        };
        f.lists.insert(list, found);
    }
    Outcome {
        fetched: match failed {
            Some(e) => Err(e),
            None => Ok(f),
        },
        held,
    }
}

// ---- The store ----

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Known {
    fetched_ms: u64,
    error: Option<String>,
    /// Unix seconds.
    held_until: Option<u64>,
    fails: u32,
    seen: Seen,
    fetched: Fetched,
}

#[derive(Default)]
struct Slot {
    /// Tells this slot from one made after the credential was forgotten.
    id: u64,
    known: Known,
    loading: bool,
    /// When a fetch last started.
    tried_ms: u64,
}

#[derive(Default)]
struct Slots {
    next_id: u64,
    by_cred: HashMap<String, Slot>,
}

impl Slots {
    fn slot(&mut self, cred: &str) -> &mut Slot {
        let next_id = &mut self.next_id;
        self.by_cred.entry(cred.to_string()).or_insert_with(|| {
            *next_id += 1;
            Slot {
                id: *next_id,
                ..Slot::default()
            }
        })
    }
}

struct Inner {
    path: PathBuf,
    slots: Mutex<Slots>,
    changed: tokio::sync::Notify,
    disk: Mutex<()>,
    news: tokio::sync::broadcast::Sender<News>,
}

/// Items that newly need the person, found by a fetch: what a "GitHub:
/// needs you" notification tells.
#[derive(Debug, Clone)]
pub struct News {
    pub cred: String,
    pub login: String,
    pub items: Vec<Item>,
}

/// Each GitHub credential's feed, kept in memory and in a file.
#[derive(Clone)]
pub struct Pulls(Arc<Inner>);

impl Pulls {
    /// The feeds saved in `path`; none if it is missing or unreadable.
    pub fn open(path: PathBuf) -> Self {
        let saved: HashMap<String, Known> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut slots = Slots::default();
        for (cred, known) in saved {
            slots.slot(&cred).known = known;
        }
        Pulls(Arc::new(Inner {
            path,
            slots: Mutex::new(slots),
            changed: tokio::sync::Notify::new(),
            disk: Mutex::new(()),
            news: tokio::sync::broadcast::channel(16).0,
        }))
    }

    /// News from every fetch from now on.
    pub fn news(&self) -> tokio::sync::broadcast::Receiver<News> {
        self.0.news.subscribe()
    }

    /// Credential `cred`'s feed (`name` is what a person calls it), with
    /// `heads` the branches agents here have checked out. Waits for GitHub
    /// only when nothing is known; else answers at once and refreshes
    /// behind the answer when it is a minute old, or `refresh` asks.
    pub async fn feed(
        &self,
        cred: &str,
        name: &str,
        post: Post,
        heads: BTreeSet<Head>,
        refresh: bool,
        now_ms: u64,
    ) -> Account {
        let mut started = false;
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            {
                let mut slots = self.0.slots.lock().unwrap();
                let slot = slots.slot(cred);
                let k = &slot.known;
                let never = k.fetched_ms == 0 && k.error.is_none();
                let held = k.held_until.is_some_and(|u| u * 1000 > now_ms);
                let backoff = match k.fails {
                    0 => 0,
                    n => (FRESH_MS << (n - 1).min(8)).min(MAX_BACKOFF_MS),
                };
                let since_try = now_ms.saturating_sub(slot.tried_ms);
                let due = never
                    || (k.error.is_some() && since_try >= backoff)
                    || (k.error.is_none() && now_ms.saturating_sub(k.fetched_ms) >= FRESH_MS)
                    || (refresh && since_try >= MIN_REFRESH_MS.max(backoff));
                if !held && !slot.loading && due && !started {
                    self.start(slot, cred, &post, &heads, now_ms);
                    started = true;
                }
                if !(never && slot.loading) {
                    return account(cred, name, &slot.known, &heads);
                }
            }
            changed.await;
        }
    }

    /// The person opened `repo`#`number` at `now_ms`: what happened on it
    /// until then is no longer new.
    pub fn seen(&self, cred: &str, repo: &str, number: u64, now_ms: u64) {
        {
            let mut slots = self.0.slots.lock().unwrap();
            let seen = &mut slots.slot(cred).known.seen;
            let at = seen.at.entry(key(repo, number)).or_default();
            *at = (*at).max(now_ms);
            seen.at
                .retain(|_, t| now_ms.saturating_sub(*t) < SEEN_KEEP_MS);
        }
        self.save();
    }

    /// One pull request in full.
    pub async fn pull(
        &self,
        post: Post,
        repo: &str,
        number: u64,
        now_ms: u64,
    ) -> anyhow::Result<Pull> {
        let (owner, name) = repo
            .split_once('/')
            .filter(|(o, n)| crate::projects::valid_name(o) && crate::projects::valid_name(n))
            .ok_or_else(|| anyhow::anyhow!("{repo:?} is not owner/name"))?;
        let reply = post(json!({
            "query": PULL_QUERY,
            "variables": { "owner": owner, "name": name, "number": number },
        }))
        .await?;
        let data = read(reply, now_ms / 1000)
            .0
            .map_err(|e| anyhow::anyhow!("{}", e.message()))?;
        let pr = &data["repository"]["pullRequest"];
        if !pr.is_object() {
            anyhow::bail!("{repo}#{number} is not a pull request GitHub shows this account");
        }
        detail(pr)
    }

    /// Drops `cred`'s feed: its token changed or was removed.
    pub fn forget(&self, cred: &str) {
        self.0.slots.lock().unwrap().by_cred.remove(cred);
        self.0.changed.notify_waiters();
        self.save();
    }

    fn start(&self, slot: &mut Slot, cred: &str, post: &Post, heads: &BTreeSet<Head>, now_ms: u64) {
        slot.loading = true;
        slot.tried_ms = now_ms;
        let (me, cred, post, heads, id) = (
            self.clone(),
            cred.to_string(),
            post.clone(),
            heads.clone(),
            slot.id,
        );
        tokio::spawn(async move {
            let out = fetch(&post, &heads, now_ms).await;
            if let Some(slot) =
                me.0.slots
                    .lock()
                    .unwrap()
                    .by_cred
                    .get_mut(&cred)
                    .filter(|s| s.id == id)
            {
                slot.loading = false;
                let k = &mut slot.known;
                k.held_until = out.held;
                match out.fetched {
                    Ok(f) => {
                        let before = k.fetched_ms;
                        if k.seen.baseline_ms == 0 {
                            k.seen.baseline_ms = now_ms;
                        }
                        let old = classify(&k.fetched, &heads, &k.seen)[0].clone();
                        k.fetched = f;
                        k.fetched_ms = now_ms;
                        k.error = None;
                        k.fails = 0;
                        if before > 0 {
                            let now_needing = classify(&k.fetched, &heads, &k.seen);
                            let items: Vec<Item> = newly_needing(&old, &now_needing[0])
                                .into_iter()
                                .cloned()
                                .collect();
                            if !items.is_empty() {
                                // Nobody listening is fine: then nobody wants to hear.
                                let _ = me.0.news.send(News {
                                    cred: cred.clone(),
                                    login: k.fetched.login.clone(),
                                    items,
                                });
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("GitHub feed for {cred}: {}", e.message());
                        k.error = Some(e.message());
                        k.fails += 1;
                    }
                }
            }
            me.0.changed.notify_waiters();
            me.save();
        });
    }

    fn save(&self) {
        let _disk = self.0.disk.lock().unwrap();
        let known: HashMap<String, Known> = self
            .0
            .slots
            .lock()
            .unwrap()
            .by_cred
            .iter()
            .map(|(c, s)| (c.clone(), s.known.clone()))
            .collect();
        let written = serde_json::to_vec(&known)
            .map_err(std::io::Error::other)
            .and_then(|b| crate::fsutil::write_private(&self.0.path, &b));
        if let Err(e) = written {
            tracing::warn!("saving {}: {e}", self.0.path.display());
        }
    }
}

/// Items in `new` that need the person and have news they did not have in `old`.
pub fn newly_needing<'a>(old: &[Item], new: &'a [Item]) -> Vec<&'a Item> {
    let before: HashMap<String, &Item> = old.iter().map(|i| (key(&i.repo, i.number), i)).collect();
    new.iter()
        .filter(|i| {
            i.fresh
                && before
                    .get(&key(&i.repo, i.number))
                    .is_none_or(|b| !b.fresh || b.updated != i.updated)
        })
        .collect()
}

fn account(cred: &str, name: &str, k: &Known, heads: &BTreeSet<Head>) -> Account {
    let [needs, mine, agents] = classify(&k.fetched, heads, &k.seen);
    Account {
        credential: cred.into(),
        name: name.into(),
        login: k.fetched.login.clone(),
        avatar: k.fetched.avatar.clone(),
        needs,
        mine,
        agents,
        fetched_ms: k.fetched_ms,
        error: k.error.clone(),
        limited_until: k.held_until,
    }
}

// ---- One pull request ----

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawComment {
    #[serde(default)]
    author: Option<Login>,
    #[serde(default)]
    body: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    url: String,
}

impl From<RawComment> for Comment {
    fn from(c: RawComment) -> Comment {
        Comment {
            author: c.author.map(|a| a.login).unwrap_or_default(),
            body: c.body,
            at: c.created_at,
            url: c.url,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawFullThread {
    is_resolved: bool,
    #[serde(default)]
    is_outdated: bool,
    #[serde(default)]
    path: String,
    #[serde(default)]
    line: Option<u32>,
    comments: Conn<RawComment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReview {
    #[serde(default)]
    author: Option<Login>,
    state: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    submitted_at: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawContext {
    #[serde(rename = "__typename")]
    typename: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    details_url: Option<String>,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    target_url: Option<String>,
}

fn check(c: RawContext) -> Check {
    let https = |u: Option<String>| u.filter(|u| u.starts_with("https://")).unwrap_or_default();
    if c.typename == "StatusContext" {
        return Check {
            name: c.context.unwrap_or_default(),
            state: checks_of(c.state.as_deref().unwrap_or_default()),
            url: https(c.target_url),
        };
    }
    let state = match (c.status.as_deref(), c.conclusion.as_deref()) {
        (Some("COMPLETED"), Some("SUCCESS")) => Checks::Pass,
        (Some("COMPLETED"), Some("NEUTRAL" | "SKIPPED" | "STALE")) => Checks::None,
        (Some("COMPLETED"), Some(other)) => checks_of(other),
        (Some(status), _) => checks_of(status),
        _ => Checks::None,
    };
    Check {
        name: c.name.unwrap_or_default(),
        state,
        url: https(c.details_url),
    }
}

fn list<T: serde::de::DeserializeOwned>(v: &Value) -> Vec<T> {
    serde_json::from_value::<Conn<T>>(v.clone())
        .map(|c| c.nodes.into_iter().flatten().collect())
        .unwrap_or_default()
}

fn detail(pr: &Value) -> anyhow::Result<Pull> {
    let node: Node = serde_json::from_value(json!({
        "__typename": "PullRequest",
        "number": pr["number"], "title": pr["title"], "url": pr["url"],
        "createdAt": pr["createdAt"], "updatedAt": pr["updatedAt"],
        "author": pr["author"], "repository": pr["repository"], "isDraft": pr["isDraft"],
        "mergeable": pr["mergeable"], "reviewDecision": pr["reviewDecision"],
        "headRefName": pr["headRefName"], "headRepository": pr["headRepository"],
        "commits": pr["commits"],
    }))?;
    let item = item(&node, "", &Seen::default());
    let rollup = &pr["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"];
    let mut checks: Vec<Check> = list::<RawContext>(rollup).into_iter().map(check).collect();
    // What needs looking at first: failing, then running, then passed.
    let rank = |c: &Check| match c.state {
        Checks::Fail => 0,
        Checks::Pending => 1,
        Checks::Pass => 2,
        Checks::None => 3,
    };
    checks.sort_by_key(rank);
    let state = match pr["state"].as_str() {
        Some("MERGED") => "merged",
        Some("CLOSED") => "closed",
        _ => "open",
    };
    let clone_url = item
        .head
        .as_ref()
        .map(|h| h.repo.as_str())
        .filter(|r| {
            r.split_once('/').is_some_and(|(o, n)| {
                crate::projects::valid_name(o) && crate::projects::valid_name(n)
            })
        })
        .map(|r| format!("https://github.com/{r}"));
    Ok(Pull {
        state: state.into(),
        body: pr["body"].as_str().unwrap_or_default().into(),
        base: pr["baseRefName"].as_str().unwrap_or_default().into(),
        additions: pr["additions"].as_u64().unwrap_or(0),
        deletions: pr["deletions"].as_u64().unwrap_or(0),
        changed_files: pr["changedFiles"].as_u64().unwrap_or(0),
        checks,
        reviews: list::<RawReview>(&pr["reviews"])
            .into_iter()
            .map(|r| ReviewInfo {
                author: r.author.map(|a| a.login).unwrap_or_default(),
                state: review_of(Some(r.state.as_str())),
                body: r.body,
                at: r.submitted_at.unwrap_or_default(),
            })
            .collect(),
        threads: list::<RawFullThread>(&pr["reviewThreads"])
            .into_iter()
            .map(|t| Thread {
                path: t.path,
                line: t.line,
                resolved: t.is_resolved,
                outdated: t.is_outdated,
                comments: t
                    .comments
                    .nodes
                    .into_iter()
                    .flatten()
                    .map(Comment::from)
                    .collect(),
            })
            .collect(),
        comments: list::<RawComment>(&pr["comments"])
            .into_iter()
            .map(Comment::from)
            .collect(),
        clone_url,
        item,
    })
}
