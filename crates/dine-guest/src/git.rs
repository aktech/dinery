//! A project's changes, commits and push status, read with git inside the
//! sandbox. dined parses the result as untrusted input.

use dine_proto::changes::{
    ChangedFile, Commit, FileStatus, MAX_COMMITS, MAX_DIFF, MAX_FILES, ProjectChanges,
};
use dine_proto::unpushed::{Branch, Dirty, MAX_BRANCHES, MAX_DIRTY, MAX_REPOS, Repo, Report};
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::Path;
use std::process::Command;

/// Untracked files larger than this are not read to count their lines.
const MAX_COUNTED: u64 = 1 << 20;

fn git(dir: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .output()
}

fn git_ok(dir: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = git(dir, args)?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

/// The checked-out branch of each git project directly under `root`, or the
/// short commit when HEAD is detached. Directories that are not git
/// repositories are left out.
pub fn branches(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for e in entries.flatten() {
        let dir = e.path();
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !dir.join(".git").exists() {
            continue;
        }
        // symbolic-ref also names a branch that has no commit yet.
        let named = git_ok(&dir, &["symbolic-ref", "--short", "-q", "HEAD"])
            .or_else(|_| git_ok(&dir, &["rev-parse", "--short", "HEAD"]));
        if let Ok(b) = named {
            let b = String::from_utf8_lossy(&b).trim().to_owned();
            if !b.is_empty() {
                out.insert(name, b);
            }
        }
    }
    out
}

pub fn changes(dir: &Path, name: &str) -> io::Result<ProjectChanges> {
    let status = git_ok(
        dir,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )?;
    let mut c = ProjectChanges {
        name: name.to_owned(),
        branch: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        files: Vec::new(),
        more_files: false,
        commits: Vec::new(),
    };
    let text = String::from_utf8_lossy(&status);
    let mut records = text.split('\0').filter(|r| !r.is_empty());
    while let Some(r) = records.next() {
        if let Some(h) = r.strip_prefix("# ") {
            match h.split_once(' ') {
                Some(("branch.head", b)) if b != "(detached)" => c.branch = Some(b.into()),
                Some(("branch.upstream", u)) => c.upstream = Some(u.into()),
                Some(("branch.ab", ab)) => {
                    for part in ab.split(' ') {
                        if let Some(n) = part.strip_prefix('+') {
                            c.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            c.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        let file = match r.as_bytes().first() {
            Some(b'1') => r
                .splitn(9, ' ')
                .collect::<Vec<_>>()
                .get(8)
                .map(|p| (p.to_string(), kind(r.get(2..4).unwrap_or("")), None)),
            Some(b'2') => {
                let path = r.splitn(10, ' ').nth(9).map(str::to_owned);
                let from = records.next().map(str::to_owned);
                path.map(|p| (p, FileStatus::Renamed, from))
            }
            Some(b'u') => r
                .splitn(11, ' ')
                .nth(10)
                .map(|p| (p.to_owned(), FileStatus::Conflicted, None)),
            Some(b'?') => r
                .get(2..)
                .map(|p| (p.to_owned(), FileStatus::Untracked, None)),
            _ => None,
        };
        if let Some((path, status, from)) = file {
            c.files.push(ChangedFile {
                path,
                status,
                from,
                added: None,
                removed: None,
            });
        }
    }

    let counts = numstat(dir);
    for f in &mut c.files {
        let (added, removed) = match f.status {
            FileStatus::Untracked => (count_lines(&dir.join(&f.path)), Some(0)),
            _ => counts.get(&f.path).copied().unwrap_or((Some(0), Some(0))),
        };
        // A binary file has no line counts either way.
        (f.added, f.removed) = if added.is_none() {
            (None, None)
        } else {
            (added, removed)
        };
    }
    c.files.sort_by(|a, b| a.path.cmp(&b.path));
    if c.files.len() > MAX_FILES {
        c.files.truncate(MAX_FILES);
        c.more_files = true;
    }

    c.commits = log(dir);
    for (i, k) in c.commits.iter_mut().enumerate() {
        k.pushed = c.upstream.is_some() && i >= c.ahead as usize;
    }
    Ok(c)
}

/// The type of a change from porcelain's two status letters.
fn kind(xy: &str) -> FileStatus {
    if xy.contains('D') {
        FileStatus::Deleted
    } else if xy.contains('A') {
        FileStatus::Added
    } else {
        FileStatus::Modified
    }
}

/// Lines added and removed against HEAD, by path. Binary files map to `None`.
fn numstat(dir: &Path) -> HashMap<String, (Option<u32>, Option<u32>)> {
    let out = git_ok(dir, &["diff", "--numstat", "-z", "--no-ext-diff", "HEAD"])
        .or_else(|_| {
            git_ok(
                dir,
                &["diff", "--numstat", "-z", "--no-ext-diff", "--cached"],
            )
        })
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&out);
    let mut map = HashMap::new();
    let mut records = text.split('\0');
    while let Some(r) = records.next() {
        let mut fields = r.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        // A rename leaves the path empty and gives "from" and "to" next.
        let path = if path.is_empty() {
            records.next();
            records.next().unwrap_or("").to_owned()
        } else {
            path.to_owned()
        };
        map.insert(path, (a.parse().ok(), d.parse().ok()));
    }
    map
}

fn count_lines(path: &Path) -> Option<u32> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_COUNTED {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(
        bytes
            .split(|b| *b == b'\n')
            .filter(|l| !l.is_empty())
            .count() as u32,
    )
}

fn log(dir: &Path) -> Vec<Commit> {
    let n = format!("-n{MAX_COMMITS}");
    let Ok(out) = git_ok(dir, &["log", &n, "--format=%H%x1f%an%x1f%ct%x1f%s%x1e"]) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out)
        .split('\x1e')
        .filter_map(|r| {
            let mut f = r.trim_start_matches('\n').splitn(4, '\x1f');
            Some(Commit {
                hash: f.next()?.to_owned(),
                author: f.next()?.to_owned(),
                time: f.next()?.parse().ok()?,
                subject: f.next()?.to_owned(),
                pushed: false,
            })
        })
        .collect()
}

/// The diff of one changed file against the last commit. Only paths git
/// lists as changed are accepted.
pub fn diff(dir: &Path, path: &str) -> io::Result<String> {
    let c = changes(dir, "")?;
    let Some(f) = c.files.iter().find(|f| f.path == path) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{path} has no changes"),
        ));
    };
    let base = ["--no-color", "--no-ext-diff", "--no-textconv"];
    let out = match f.status {
        // An untracked file against nothing; git exits 1 when they differ.
        FileStatus::Untracked => {
            let mut a = vec!["diff", "--no-index"];
            a.extend(base);
            a.extend(["--", "/dev/null", path]);
            git(dir, &a)?.stdout
        }
        _ => {
            let mut a = vec!["diff"];
            a.extend(base);
            let head = !c.commits.is_empty();
            a.push(if head { "HEAD" } else { "--cached" });
            a.push("--");
            if let Some(from) = &f.from {
                a.push(from);
            }
            a.push(path);
            git_ok(dir, &a)?
        }
    };
    let mut text = String::from_utf8_lossy(&out).into_owned();
    if text.len() > MAX_DIFF {
        let mut cut = MAX_DIFF;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n[diff cut short]\n");
    }
    Ok(text)
}

/// Work in each git repository directly under `root` that is on no remote:
/// local commits on no remote-tracking branch and uncommitted changes, in
/// the main worktree and every linked one. A repository with no remote, or
/// one git cannot read, is left out; so is one with nothing unpushed.
pub fn unpushed(root: &Path) -> Report {
    let mut report = Report::default();
    let Ok(entries) = std::fs::read_dir(root) else {
        return report;
    };
    let mut dirs: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path())))
        .filter(|(_, d)| d.join(".git").exists())
        .collect();
    dirs.sort();
    for (name, dir) in dirs {
        if report.repos.len() >= MAX_REPOS {
            break;
        }
        if let Some(r) = unpushed_repo(name, &dir)
            && !(r.branches.is_empty() && r.dirty.is_empty())
        {
            report.repos.push(r);
        }
    }
    report
}

/// A worktree from `git worktree list --porcelain`.
struct Worktree {
    path: String,
    head: String,
    /// The branch checked out, without `refs/heads/`; `None` when detached.
    branch: Option<String>,
}

fn unpushed_repo(name: String, dir: &Path) -> Option<Repo> {
    let remotes = git_ok(dir, &["remote"]).ok()?;
    if remotes.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    let (main, linked) = worktrees(dir)?;

    let refs = git_ok(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)%00%(committerdate:unix)",
            "refs/heads",
        ],
    )
    .ok()?;
    let mut branches = Vec::new();
    for line in String::from_utf8_lossy(&refs).lines() {
        let mut f = line.split('\0');
        let (Some(full), Some(tip), Some(time)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        let Some(short) = full.strip_prefix("refs/heads/") else {
            continue;
        };
        let commits = count(dir, &["rev-list", "--count", full, "--not", "--remotes"]);
        if commits == 0 {
            continue;
        }
        let worktree = linked
            .iter()
            .find(|w| w.branch.as_deref() == Some(short))
            .map(|w| w.path.clone());
        branches.push(Branch {
            name: short.to_owned(),
            commits,
            tip: tip.to_owned(),
            tip_ms: time.parse::<u64>().unwrap_or(0) * 1000,
            worktree,
        });
    }
    for w in linked
        .iter()
        .filter(|w| w.branch.is_none() && !w.head.is_empty())
    {
        let args = [
            "rev-list",
            "--count",
            &w.head,
            "--not",
            "--remotes",
            "--branches",
        ];
        let commits = count(dir, &args);
        if commits == 0 {
            continue;
        }
        let time = git_ok(dir, &["show", "-s", "--format=%ct", &w.head])
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o).trim().parse::<u64>().ok())
            .unwrap_or(0);
        branches.push(Branch {
            name: format!("detached at {}", w.head.get(..7).unwrap_or(&w.head)),
            commits,
            tip: w.head.clone(),
            tip_ms: time * 1000,
            worktree: Some(w.path.clone()),
        });
    }
    branches.sort_by(|a, b| b.tip_ms.cmp(&a.tip_ms).then(a.name.cmp(&b.name)));
    branches.truncate(MAX_BRANCHES);

    let all: Vec<&Worktree> = std::iter::once(&main).chain(&linked).collect();
    let dirty = all
        .iter()
        .filter_map(|w| dirty(w, &all))
        .take(MAX_DIRTY)
        .collect();
    Some(Repo {
        name,
        path: main.path,
        branches,
        dirty,
    })
}

/// The uncommitted changes in worktree `w`, or `None` when it has none.
/// Another worktree's directory inside it is not one of its changes.
fn dirty(w: &Worktree, all: &[&Worktree]) -> Option<Dirty> {
    let top = Path::new(&w.path);
    let out = git_ok(
        top,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )
    .ok()?;
    let text = String::from_utf8_lossy(&out);
    let mut records = text.split('\0').filter(|r| !r.is_empty());
    let mut files = 0u32;
    let mut newest = None;
    while let Some(r) = records.next() {
        let (Some(xy), Some(path)) = (r.get(..2), r.get(3..)) else {
            continue;
        };
        // A rename or copy names its source next.
        if xy.contains(['R', 'C']) {
            records.next();
        }
        let full = top.join(path);
        if xy == "??" && path.ends_with('/') && all.iter().any(|o| Path::new(&o.path) == full) {
            continue;
        }
        files += 1;
        if let Some(ms) = mtime_ms(&full) {
            newest = newest.max(Some(ms));
        }
    }
    if files == 0 {
        return None;
    }
    let newest_ms = newest
        .or_else(|| {
            let index = git_ok(top, &["rev-parse", "--git-path", "index"]).ok()?;
            mtime_ms(&top.join(String::from_utf8_lossy(&index).trim()))
        })
        .unwrap_or(0);
    Some(Dirty {
        worktree: w.path.clone(),
        branch: w.branch.clone(),
        files,
        newest_ms,
    })
}

/// When the file at `path` was last modified, Unix ms, without following a
/// symlink.
fn mtime_ms(path: &Path) -> Option<u64> {
    let t = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64)
}

/// The main worktree of the repository at `dir` and its linked worktrees,
/// leaving out ones whose directory is gone. `None` when git cannot list
/// them or the main one is bare or gone.
fn worktrees(dir: &Path) -> Option<(Worktree, Vec<Worktree>)> {
    let out = git_ok(dir, &["worktree", "list", "--porcelain"]).ok()?;
    let text = String::from_utf8_lossy(&out);
    let mut trees = Vec::new();
    for (i, block) in text.split("\n\n").enumerate() {
        let mut w = Worktree {
            path: String::new(),
            head: String::new(),
            branch: None,
        };
        let mut skip = false;
        for line in block.lines() {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "worktree" => w.path = value.to_owned(),
                "HEAD" => w.head = value.to_owned(),
                "branch" => w.branch = value.strip_prefix("refs/heads/").map(str::to_owned),
                "bare" | "prunable" => skip = true,
                _ => {}
            }
        }
        let usable = !w.path.is_empty() && !skip && Path::new(&w.path).is_dir();
        // git lists the main worktree first.
        if i == 0 && !usable {
            return None;
        }
        if usable {
            trees.push(w);
        }
    }
    let mut trees = trees.into_iter();
    let main = trees.next()?;
    Some((main, trees.collect()))
}

/// The number git prints, or 0 when it fails.
fn count(dir: &Path, args: &[&str]) -> u32 {
    git_ok(dir, args)
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o).trim().parse().ok())
        .unwrap_or(0)
}
