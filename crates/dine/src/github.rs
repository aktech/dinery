//! The repositories a stored GitHub token can see, for the New agent screen.
//! dined asks GitHub itself; the token never leaves the machine.
//!
//! Listing all of a large account takes GitHub tens of seconds, so a list
//! is answered from what is known at once: the last list (kept on disk), or
//! else the first page (GitHub sorts by last push, so it holds the 100 most
//! recently pushed). The remaining pages load in the background, several at
//! a time, and a later request gets the merged list.
//!
//! Each page's ETag is kept with the list, and a refresh asks each page with
//! it: GitHub answers 304 for a page that did not change, which does not
//! count against the token's hourly limit, and the page keeps what it held.

use dine_proto::RepoInfo;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub const FIRST_PAGE: &str =
    "/user/repos?affiliation=owner,collaborator,organization_member&sort=pushed&per_page=100";
/// 100 repositories a page.
pub const MAX_PAGES: usize = 50;
/// A list older than this is answered, then refreshed behind the answer.
pub const STALE_MS: u64 = 5 * 60 * 1000;
/// An asked-for refresh waits this long after the last one started.
pub const MIN_REFRESH_MS: u64 = 30 * 1000;
/// Pages asked of GitHub at once.
const AT_ONCE: usize = 6;

/// One response from GitHub: the body, the address of the next page, the
/// number of the last page, and its ETag. `not_modified`: GitHub answered
/// 304 to the ETag asked with, and sent no body.
#[derive(Default)]
pub struct Page {
    pub body: String,
    pub next: Option<String>,
    pub last: Option<usize>,
    pub etag: Option<String>,
    pub not_modified: bool,
}

/// Asks GitHub for one page (a path on its API), naming the ETag of the
/// answer already held, if any.
pub type Fetch = Arc<
    dyn Fn(String, Option<String>) -> Pin<Box<dyn Future<Output = anyhow::Result<Page>> + Send>>
        + Send
        + Sync,
>;

/// Page `n` of [`FIRST_PAGE`].
pub fn page_url(n: usize) -> String {
    format!("{FIRST_PAGE}&page={n}")
}

#[derive(Deserialize)]
struct Raw {
    full_name: String,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    fork: bool,
    #[serde(default)]
    archived: bool,
    pushed_at: Option<String>,
    owner: Option<Owner>,
}

#[derive(Deserialize)]
struct Owner {
    avatar_url: Option<String>,
}

/// GitHub's avatar host: the web app's content security policy lets
/// pictures load from it and nowhere else.
const AVATAR_HOST: &str = "https://avatars.githubusercontent.com/";

impl From<Raw> for RepoInfo {
    fn from(r: Raw) -> Self {
        RepoInfo {
            name: r.full_name,
            private: r.private,
            fork: r.fork,
            archived: r.archived,
            pushed: r.pushed_at.unwrap_or_default(),
            avatar: r
                .owner
                .and_then(|o| o.avatar_url)
                .filter(|u| u.starts_with(AVATAR_HOST))
                .unwrap_or_default(),
        }
    }
}

fn parse_one(body: &str) -> anyhow::Result<RepoInfo> {
    Ok(serde_json::from_str::<Raw>(body)?.into())
}

/// GitHub's path for "owner/name", only when both parts are plain
/// names, so nothing typed can reach another endpoint.
fn repo_url(name: &str) -> Option<String> {
    let (owner, repo) = name.split_once('/')?;
    let plain = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (plain(owner) && plain(repo)).then(|| format!("/repos/{owner}/{repo}"))
}

fn parse(body: &str) -> anyhow::Result<Vec<RepoInfo>> {
    Ok(serde_json::from_str::<Vec<Raw>>(body)?
        .into_iter()
        .map(RepoInfo::from)
        .collect())
}

/// `more` added to `list` (a repository already there takes the newer
/// details), sorted by last push, newest first; never-pushed ones last.
fn merge(list: &mut Vec<RepoInfo>, more: Vec<RepoInfo>) {
    let mut by_name: HashMap<String, RepoInfo> =
        list.drain(..).map(|r| (r.name.clone(), r)).collect();
    for r in more {
        by_name.insert(r.name.clone(), r);
    }
    list.extend(by_name.into_values());
    // GitHub's UTC timestamps sort as text; an empty one sorts last.
    list.sort_by(|a, b| b.pushed.cmp(&a.pushed).then_with(|| a.name.cmp(&b.name)));
}

fn link(header: &str, want: &str) -> Option<String> {
    header.split(',').find_map(|part| {
        let (url, rel) = part.split_once(';')?;
        let url = url.trim().strip_prefix('<')?.strip_suffix('>')?;
        (rel.trim() == format!(r#"rel="{want}""#))
            .then(|| crate::github_api::path_of(url))
            .flatten()
    })
}

/// The path of the `rel="next"` address of a `Link` header, only when it
/// is on https://api.github.com, so the token cannot be sent to another host.
pub fn next_link(header: &str) -> Option<String> {
    link(header, "next")
}

/// The page number of the `rel="last"` address of a `Link` header.
pub fn last_page(header: &str) -> Option<usize> {
    let url = link(header, "last")?;
    let (_, query) = url.split_once('?')?;
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("page="))?
        .parse()
        .ok()
}

/// Asks GitHub with credential `cred`'s `token`, through dine's one client.
pub fn fetcher(gh: crate::github_api::Client, cred: String, token: String) -> Fetch {
    Arc::new(move |path: String, etag: Option<String>| {
        let (gh, cred, token) = (gh.clone(), cred.clone(), token.clone());
        Box::pin(async move {
            let source = match path.starts_with("/repos/") {
                true => crate::github_api::Source::RepoLookup,
                false => crate::github_api::Source::RepoList,
            };
            let r = gh
                .get(source, &cred, Some(&token), &path, etag.as_deref())
                .await?;
            match r.status {
                200..=299 | 304 => {}
                401 => anyhow::bail!("GitHub refused the stored token"),
                403 | 429 => {
                    anyhow::bail!(
                        "GitHub is limiting requests or the token may not list repositories"
                    )
                }
                n => anyhow::bail!("GitHub answered {n}"),
            }
            Ok(Page {
                not_modified: r.status == 304,
                next: next_link(&r.link),
                last: last_page(&r.link),
                etag: r.etag,
                body: r.body,
            })
        })
    })
}

/// Where a GitHub App installation's list is: the repositories it was
/// installed on. Its token may not ask for `/user/repos`.
const INSTALLATION_REPOS: &str = "/installation/repositories?per_page=100";

/// `inner` for a GitHub App installation's token: the list's pages are
/// asked of `/installation/repositories` instead, and its answer's
/// `repositories` read as the list.
pub fn for_installation(inner: Fetch) -> Fetch {
    Arc::new(move |url: String, etag: Option<String>| {
        let inner = inner.clone();
        Box::pin(async move {
            let page = if url == FIRST_PAGE {
                Some(1)
            } else {
                (1..=MAX_PAGES).find(|n| url == page_url(*n))
            };
            let Some(n) = page else {
                return inner(url, etag).await;
            };
            let mut p = inner(format!("{INSTALLATION_REPOS}&page={n}"), etag).await?;
            if p.not_modified {
                p.next = None;
                return Ok(p);
            }
            #[derive(Deserialize)]
            struct Wrapped {
                repositories: Vec<serde_json::Value>,
            }
            let w: Wrapped = serde_json::from_str(&p.body)?;
            p.body = serde_json::to_string(&w.repositories)?;
            // Its own page links name its own address; the list asks by number.
            p.next = None;
            Ok(p)
        })
    })
}

/// What a request for the list gets.
#[derive(Debug)]
pub struct Answer {
    pub repos: Vec<RepoInfo>,
    /// More pages, or a fresher list, are on their way: ask again shortly.
    pub loading: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct Known {
    /// When the whole list was fetched (ms since the epoch); 0 if only part.
    at: u64,
    repos: Vec<RepoInfo>,
    /// What each page asked answered, by its address: for asking again
    /// with its ETag.
    #[serde(default)]
    pages: HashMap<String, Memo>,
}

/// One page as GitHub last answered it.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Memo {
    etag: Option<String>,
    /// The repositories it held, by name (their details are in the list).
    names: Vec<String>,
    next: Option<String>,
    last: Option<usize>,
}

#[derive(Default)]
struct Slot {
    /// Tells this slot from one made after the credential was forgotten,
    /// so a fetch with the old token cannot fill the new one.
    id: u64,
    known: Option<Known>,
    loading: bool,
    failed: Option<String>,
    /// When a fetch last started (ms since the epoch).
    started: u64,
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

    /// The slot for `cred`, if it is still the one with `id`.
    fn current(&mut self, cred: &str, id: u64) -> Option<&mut Slot> {
        self.by_cred.get_mut(cred).filter(|s| s.id == id)
    }
}

struct Inner {
    path: PathBuf,
    slots: Mutex<Slots>,
    changed: tokio::sync::Notify,
    /// One write of `path` at a time.
    disk: Mutex<()>,
}

/// Each credential's list, kept in memory and in a file.
#[derive(Clone)]
pub struct RepoLists(Arc<Inner>);

impl RepoLists {
    /// The lists saved in `path`; none if it is missing or unreadable.
    pub fn open(path: PathBuf) -> Self {
        let saved: HashMap<String, Known> = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut slots = Slots::default();
        for (cred, known) in saved {
            slots.slot(&cred).known = Some(known);
        }
        RepoLists(Arc::new(Inner {
            path,
            slots: Mutex::new(slots),
            changed: tokio::sync::Notify::new(),
            disk: Mutex::new(()),
        }))
    }

    /// `cred`'s list as known now, refreshed in the background when older
    /// than [`STALE_MS`] or when `refresh`. With nothing known, waits for
    /// GitHub's first page only.
    pub async fn list(
        &self,
        cred: &str,
        fetch: Fetch,
        refresh: bool,
        now: u64,
    ) -> anyhow::Result<Answer> {
        let mut started = false;
        loop {
            let changed = self.0.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            {
                let mut slots = self.0.slots.lock().unwrap();
                let slot = slots.slot(cred);
                if let Some(at) = slot.known.as_ref().map(|k| k.at) {
                    let asked = refresh && now.saturating_sub(slot.started) >= MIN_REFRESH_MS;
                    if asked || now.saturating_sub(at) >= STALE_MS {
                        self.start(slot, cred, &fetch, now);
                    }
                    let known = slot.known.as_ref().map(|k| k.repos.clone());
                    return Ok(Answer {
                        repos: known.unwrap_or_default(),
                        loading: slot.loading,
                    });
                }
                if !slot.loading {
                    if started {
                        anyhow::bail!(
                            "{}",
                            slot.failed
                                .as_deref()
                                .unwrap_or("the GitHub credential changed; ask again")
                        );
                    }
                    self.start(slot, cred, &fetch, now);
                    started = true;
                }
            }
            changed.await;
        }
    }

    /// Starts fetching `cred`'s list if none is known or it is stale.
    pub fn warm(&self, cred: &str, fetch: Fetch, now: u64) {
        let mut slots = self.0.slots.lock().unwrap();
        let slot = slots.slot(cred);
        if slot
            .known
            .as_ref()
            .is_none_or(|k| now.saturating_sub(k.at) >= STALE_MS)
        {
            self.start(slot, cred, &fetch, now);
        }
    }

    /// The repository `name` ("owner/name"), asked of GitHub directly, for
    /// one the list does not hold yet (just created or renamed). It joins
    /// `cred`'s list.
    pub async fn lookup(&self, cred: &str, fetch: Fetch, name: &str) -> anyhow::Result<RepoInfo> {
        let url = repo_url(name).ok_or_else(|| anyhow::anyhow!("{name:?} is not owner/name"))?;
        let id = self.0.slots.lock().unwrap().slot(cred).id;
        let page = fetch(url, None).await?;
        let r = parse_one(&page.body)?;
        if let Some(slot) = self.0.slots.lock().unwrap().current(cred, id)
            && let Some(known) = slot.known.as_mut()
        {
            merge(&mut known.repos, vec![r.clone()]);
        }
        self.0.changed.notify_waiters();
        self.save();
        Ok(r)
    }

    /// Drops `cred`'s list, in memory and on disk: its token changed.
    pub fn forget(&self, cred: &str) {
        self.0.slots.lock().unwrap().by_cred.remove(cred);
        // A request waiting on the old token's first page stops waiting.
        self.0.changed.notify_waiters();
        self.save();
    }

    fn start(&self, slot: &mut Slot, cred: &str, fetch: &Fetch, now: u64) {
        if slot.loading {
            return;
        }
        slot.loading = true;
        slot.failed = None;
        slot.started = now;
        // What the last whole list held, to ask each page with its ETag.
        let before = slot.known.clone().filter(|k| !k.pages.is_empty());
        let (me, cred, fetch, id) = (self.clone(), cred.to_string(), fetch.clone(), slot.id);
        tokio::spawn(async move {
            let result = me.fetch_all(&cred, id, fetch, before).await;
            if let Some(slot) = me.0.slots.lock().unwrap().current(&cred, id) {
                slot.loading = false;
                match result {
                    Ok((repos, pages)) => {
                        slot.known = Some(Known {
                            at: now,
                            repos,
                            pages,
                        })
                    }
                    Err(e) => {
                        tracing::warn!("listing GitHub repositories for {cred}: {e:#}");
                        slot.failed = Some(e.to_string());
                    }
                }
            }
            me.0.changed.notify_waiters();
            me.save();
        });
    }

    /// Every page, several at a time, each merged into the known list as it
    /// arrives so a request meanwhile sees it.
    async fn fetch_all(
        &self,
        cred: &str,
        id: u64,
        fetch: Fetch,
        before: Option<Known>,
    ) -> anyhow::Result<(Vec<RepoInfo>, HashMap<String, Memo>)> {
        let before = Arc::new(before);
        let ask = |url: String| {
            let (fetch, before) = (fetch.clone(), before.clone());
            async move {
                let memo = before.as_ref().as_ref().and_then(|k| k.pages.get(&url));
                let page = fetch(url.clone(), memo.and_then(|m| m.etag.clone())).await?;
                let (repos, memo) = match (page.not_modified, memo, before.as_ref()) {
                    (true, Some(m), Some(k)) => {
                        let held: Vec<RepoInfo> = k
                            .repos
                            .iter()
                            .filter(|r| m.names.contains(&r.name))
                            .cloned()
                            .collect();
                        (held, m.clone())
                    }
                    (true, ..) => anyhow::bail!("GitHub answered 304 to a page dine did not hold"),
                    (false, ..) => {
                        let repos = parse(&page.body)?;
                        let memo = Memo {
                            etag: page.etag,
                            names: repos.iter().map(|r| r.name.clone()).collect(),
                            next: page.next,
                            last: page.last,
                        };
                        (repos, memo)
                    }
                };
                anyhow::Ok((url, repos, memo))
            }
        };
        let mut pages = HashMap::new();
        let (url, repos, first) = ask(FIRST_PAGE.to_string()).await?;
        let mut all = Vec::new();
        self.add(cred, id, &mut all, repos);
        pages.insert(url, first.clone());
        // GitHub names the last page, so the rest can be asked at once;
        // without it, each page names the next.
        let follow = first.last.is_none();
        let mut queue: std::collections::VecDeque<String> = match first.last {
            Some(last) => (2..=last.min(MAX_PAGES)).map(page_url).collect(),
            None => first.next.clone().into_iter().collect(),
        };
        let mut asked = 1 + queue.len();
        let mut running = tokio::task::JoinSet::new();
        loop {
            while running.len() < AT_ONCE
                && let Some(url) = queue.pop_front()
            {
                running.spawn(ask(url));
            }
            let Some(page) = running.join_next().await else {
                break;
            };
            let (url, repos, memo) = page??;
            self.add(cred, id, &mut all, repos);
            if follow
                && asked < MAX_PAGES
                && let Some(next) = memo.next.clone()
            {
                queue.push_back(next);
                asked += 1;
            }
            pages.insert(url, memo);
        }
        Ok((all, pages))
    }

    fn add(&self, cred: &str, id: u64, all: &mut Vec<RepoInfo>, repos: Vec<RepoInfo>) {
        merge(all, repos.clone());
        if let Some(slot) = self.0.slots.lock().unwrap().current(cred, id) {
            let known = slot.known.get_or_insert(Known {
                at: 0,
                repos: Vec::new(),
                pages: HashMap::new(),
            });
            merge(&mut known.repos, repos);
        }
        self.0.changed.notify_waiters();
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
            .filter_map(|(c, s)| Some((c.clone(), s.known.clone()?)))
            .collect();
        let written = serde_json::to_vec(&known)
            .map_err(std::io::Error::other)
            .and_then(|b| crate::fsutil::write_private(&self.0.path, &b));
        if let Err(e) = written {
            tracing::warn!("saving {}: {e}", self.0.path.display());
        }
    }
}
