//! Finding work in a sandbox's repositories that is on no remote.

use dine_guest::git::unpushed;
use dine_proto::unpushed::{Branch, Repo};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A fresh directory. Tests run in parallel threads of one process and the
/// clock can repeat, so a counter keeps two calls from sharing a directory.
fn tmp(tag: &str) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!(
        "dine-unpushed-{tag}-{}-{seq}-{n}",
        std::process::id()
    ));
    std::fs::create_dir(&d).unwrap();
    d.canonicalize().unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Alice Example",
            "-c",
            "user.email=alice@example.com",
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn write(dir: &Path, path: &str, body: &str) {
    let f = dir.join(path);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, body).unwrap();
}

fn commit(dir: &Path, file: &str) {
    write(dir, file, file);
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", file]);
}

fn have_git() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

/// A root holding `app`: a clone of a bare remote with `main` pushed.
fn root() -> (PathBuf, PathBuf) {
    let remote = tmp("remote");
    git(&remote, &["init", "--bare", "-q"]);
    let seed = tmp("seed");
    git(&seed, &["init", "-q"]);
    commit(&seed, "README.md");
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "origin", "main"]);
    let root = tmp("root");
    git(&root, &["clone", "-q", remote.to_str().unwrap(), "app"]);
    let app = root.join("app");
    (root, app)
}

fn repo<'a>(r: &'a dine_proto::unpushed::Report, name: &str) -> &'a Repo {
    r.repos
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{name} not reported: {r:?}"))
}

fn tip(dir: &Path, rev: &str) -> (String, u64) {
    let sha = git(dir, &["rev-parse", rev]);
    let t: u64 = git(dir, &["show", "-s", "--format=%ct", rev])
        .parse()
        .unwrap();
    (sha, t * 1000)
}

#[test]
fn a_clean_pushed_repo_is_not_reported() {
    if !have_git() {
        return;
    }
    let (root, _) = root();
    assert!(unpushed(&root).repos.is_empty());
}

#[test]
fn a_local_branch_with_unpushed_commits_is_reported() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    git(&app, &["checkout", "-q", "-b", "feature"]);
    commit(&app, "a.txt");
    commit(&app, "b.txt");
    git(&app, &["checkout", "-q", "main"]);
    let (sha, ms) = tip(&app, "feature");

    let r = unpushed(&root);
    let app_repo = repo(&r, "app");
    assert_eq!(app_repo.path, app.to_str().unwrap());
    assert_eq!(
        app_repo.branches,
        vec![Branch {
            name: "feature".into(),
            commits: 2,
            tip: sha,
            tip_ms: ms,
            worktree: None,
        }]
    );
    assert!(app_repo.dirty.is_empty());
}

#[test]
fn a_repo_without_a_remote_is_skipped() {
    if !have_git() {
        return;
    }
    let root = tmp("root");
    let lone = root.join("lone");
    std::fs::create_dir(&lone).unwrap();
    git(&lone, &["init", "-q"]);
    commit(&lone, "a.txt");
    write(&lone, "dirty.txt", "x");
    assert!(unpushed(&root).repos.is_empty());
}

#[test]
fn a_branch_pushed_to_another_remote_is_not_reported() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    let backup = tmp("backup");
    git(&backup, &["init", "--bare", "-q"]);
    git(&app, &["remote", "add", "backup", backup.to_str().unwrap()]);
    git(&app, &["checkout", "-q", "-b", "saved"]);
    commit(&app, "a.txt");
    git(&app, &["push", "-q", "backup", "saved"]);
    assert!(unpushed(&root).repos.is_empty());
}

#[test]
fn a_linked_worktree_on_a_new_branch_is_reported_with_its_path() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    let wt = app.join(".claude/worktrees/x");
    git(
        &app,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "agent-x",
            wt.to_str().unwrap(),
        ],
    );
    commit(&wt, "work.txt");
    let (sha, ms) = tip(&app, "agent-x");

    let r = unpushed(&root);
    assert_eq!(
        repo(&r, "app").branches,
        vec![Branch {
            name: "agent-x".into(),
            commits: 1,
            tip: sha,
            tip_ms: ms,
            worktree: Some(wt.to_str().unwrap().into()),
        }]
    );
    // The worktree's own directory inside the main one is not a change there.
    assert!(repo(&r, "app").dirty.is_empty(), "{r:?}");
}

#[test]
fn a_detached_linked_worktree_with_a_commit_is_reported() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    let wt = tmp("detached");
    std::fs::remove_dir(&wt).unwrap();
    git(
        &app,
        &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()],
    );
    commit(&wt, "loose.txt");
    let (sha, ms) = tip(&wt, "HEAD");

    let r = unpushed(&root);
    assert_eq!(
        repo(&r, "app").branches,
        vec![Branch {
            name: format!("detached at {}", &sha[..7]),
            commits: 1,
            tip: sha,
            tip_ms: ms,
            worktree: Some(wt.to_str().unwrap().into()),
        }]
    );
}

fn mtime_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[test]
fn a_linked_worktree_with_an_uncommitted_file_is_dirty() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    let wt = tmp("wip");
    std::fs::remove_dir(&wt).unwrap();
    git(
        &app,
        &["worktree", "add", "-q", "-b", "wip", wt.to_str().unwrap()],
    );
    write(&wt, "notes/draft.txt", "half done");
    write(&wt, "README.md", "changed");
    std::fs::write(wt.join(".gitignore"), "*.log\n").unwrap();
    git(&wt, &["add", ".gitignore"]);
    git(&wt, &["commit", "-q", "-m", "ignore logs"]);
    write(&wt, "build.log", "ignored");
    let newest = mtime_ms(&wt.join("README.md")).max(mtime_ms(&wt.join("notes/draft.txt")));

    let r = unpushed(&root);
    let d = &repo(&r, "app").dirty;
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].worktree, wt.to_str().unwrap());
    assert_eq!(d[0].branch.as_deref(), Some("wip"));
    assert_eq!(d[0].files, 2);
    assert!(newest.abs_diff(d[0].newest_ms) <= 1, "{newest} vs {d:?}");
}

#[test]
fn a_worktree_with_only_deletions_dates_from_its_index() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    std::fs::remove_file(app.join("README.md")).unwrap();
    let r = unpushed(&root);
    // git status may refresh the index, so it is dated after the report.
    let index = mtime_ms(&app.join(".git/index"));
    let d = &repo(&r, "app").dirty;
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].worktree, app.to_str().unwrap());
    assert_eq!(d[0].branch.as_deref(), Some("main"));
    assert_eq!(d[0].files, 1);
    assert!(index.abs_diff(d[0].newest_ms) <= 1, "{index} vs {d:?}");
}

#[test]
fn a_removed_worktree_directory_is_skipped() {
    if !have_git() {
        return;
    }
    let (root, app) = root();
    let wt = tmp("gone");
    std::fs::remove_dir(&wt).unwrap();
    git(
        &app,
        &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()],
    );
    commit(&wt, "loose.txt");
    write(&wt, "dirty.txt", "x");
    std::fs::remove_dir_all(&wt).unwrap();
    assert!(unpushed(&root).repos.is_empty());
}
