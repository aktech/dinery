//! Reading a project's changes, commits and push status with git.

use dine_guest::git::{changes, diff};
use dine_proto::changes::{FileStatus, MAX_DIFF};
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
    let d = std::env::temp_dir().join(format!("dine-git-{tag}-{}-{seq}-{n}", std::process::id()));
    std::fs::create_dir(&d).unwrap();
    d
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Alice Example",
            "-c",
            "user.email=alice@example.com",
        ])
        .args([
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
}

fn write(dir: &Path, path: &str, body: &str) {
    let f = dir.join(path);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, body).unwrap();
}

/// A repository with an `origin` remote and two pushed commits.
fn repo() -> PathBuf {
    let remote = tmp("remote");
    git(&remote, &["init", "--bare", "-q"]);
    let r = tmp("work");
    git(&r, &["init", "-q"]);
    write(&r, "README.md", "hello\n");
    write(&r, "src/old.txt", "a\nb\n");
    write(&r, "gone.txt", "bye\n");
    git(&r, &["add", "."]);
    git(&r, &["commit", "-q", "-m", "First commit"]);
    write(&r, "README.md", "hello\nworld\n");
    git(&r, &["commit", "-q", "-am", "Say world"]);
    git(&r, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git(&r, &["push", "-q", "-u", "origin", "main"]);
    r
}

fn have_git() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

#[test]
fn reports_changed_files_with_line_counts() {
    if !have_git() {
        return;
    }
    let r = repo();
    write(&r, "README.md", "hello\nthere\nworld\n");
    write(&r, "new/notes.md", "one\ntwo\nthree\n");
    std::fs::remove_file(r.join("gone.txt")).unwrap();
    git(&r, &["mv", "src/old.txt", "src/new.txt"]);
    std::fs::write(r.join("logo.png"), [0x89, b'P', b'N', b'G', 0, 1, 2]).unwrap();

    let c = changes(&r, "demo").unwrap();
    assert_eq!(c.name, "demo");
    let by = |p: &str| {
        c.files
            .iter()
            .find(|f| f.path == p)
            .unwrap_or_else(|| panic!("{p} missing: {:?}", c.files))
    };
    let readme = by("README.md");
    assert_eq!(
        (readme.status, readme.added, readme.removed),
        (FileStatus::Modified, Some(1), Some(0))
    );
    let notes = by("new/notes.md");
    assert_eq!(
        (notes.status, notes.added, notes.removed),
        (FileStatus::Untracked, Some(3), Some(0))
    );
    assert_eq!(by("gone.txt").status, FileStatus::Deleted);
    let moved = by("src/new.txt");
    assert_eq!(
        (moved.status, moved.from.as_deref()),
        (FileStatus::Renamed, Some("src/old.txt"))
    );
    let png = by("logo.png");
    assert_eq!(
        (png.added, png.removed),
        (None, None),
        "binary files have no line counts"
    );
    assert!(!c.more_files);
}

#[test]
fn reports_branch_commits_and_what_is_not_pushed() {
    if !have_git() {
        return;
    }
    let r = repo();
    let c = changes(&r, "demo").unwrap();
    assert_eq!(c.branch.as_deref(), Some("main"));
    assert_eq!(c.upstream.as_deref(), Some("origin/main"));
    assert_eq!((c.ahead, c.behind), (0, 0));
    assert!(c.files.is_empty());
    assert_eq!(
        c.commits
            .iter()
            .map(|k| k.subject.as_str())
            .collect::<Vec<_>>(),
        ["Say world", "First commit"]
    );
    assert!(
        c.commits
            .iter()
            .all(|k| k.pushed && k.author == "Alice Example" && k.hash.len() == 40)
    );

    write(&r, "README.md", "changed\n");
    git(&r, &["commit", "-q", "-am", "Local only"]);
    let c = changes(&r, "demo").unwrap();
    assert_eq!(c.ahead, 1);
    assert_eq!(
        c.commits
            .iter()
            .map(|k| (k.subject.as_str(), k.pushed))
            .collect::<Vec<_>>(),
        [
            ("Local only", false),
            ("Say world", true),
            ("First commit", true)
        ]
    );
}

#[test]
fn a_new_repository_without_commits_or_upstream_still_reports() {
    if !have_git() {
        return;
    }
    let r = tmp("fresh");
    git(&r, &["init", "-q"]);
    write(&r, "a.txt", "x\n");
    let c = changes(&r, "fresh").unwrap();
    assert_eq!(c.upstream, None);
    assert!(c.commits.is_empty());
    assert_eq!(c.files.len(), 1);
    assert_eq!(c.files[0].status, FileStatus::Untracked);
}

#[test]
fn diffs_changed_files_only() {
    if !have_git() {
        return;
    }
    let r = repo();
    write(&r, "README.md", "hello\nthere\nworld\n");
    write(&r, "new/notes.md", "one\n");
    let d = diff(&r, "README.md").unwrap();
    assert!(d.contains("+there"), "{d}");
    let d = diff(&r, "new/notes.md").unwrap();
    assert!(
        d.contains("+one"),
        "untracked files diff against nothing: {d}"
    );

    // Paths git does not list as changed are refused, so a client cannot
    // read arbitrary files through the diff.
    for p in [
        "src/old.txt",
        "../../../etc/passwd",
        "/etc/passwd",
        "--output=/tmp/x",
    ] {
        assert!(diff(&r, p).is_err(), "{p}");
    }
}

#[test]
fn a_huge_diff_is_cut_short() {
    if !have_git() {
        return;
    }
    let r = repo();
    write(&r, "README.md", &"a long line of text\n".repeat(40_000));
    let d = diff(&r, "README.md").unwrap();
    assert!(d.len() <= MAX_DIFF + 200, "{}", d.len());
    assert!(d.ends_with("[diff cut short]\n"));
}

#[test]
fn branches_name_each_project_and_show_a_short_sha_when_detached() {
    let root = tmp("branches");
    let on_main = root.join("api");
    std::fs::create_dir_all(&on_main).unwrap();
    git(&on_main, &["init", "-q"]);
    write(&on_main, "a.txt", "one\n");
    git(&on_main, &["add", "a.txt"]);
    git(&on_main, &["commit", "-q", "-m", "first"]);

    let feature = root.join("web");
    std::fs::create_dir_all(&feature).unwrap();
    git(&feature, &["init", "-q"]);
    write(&feature, "a.txt", "one\n");
    git(&feature, &["add", "a.txt"]);
    git(&feature, &["commit", "-q", "-m", "first"]);
    git(&feature, &["switch", "-q", "-c", "feature/login"]);

    let detached = root.join("docs");
    std::fs::create_dir_all(&detached).unwrap();
    git(&detached, &["init", "-q"]);
    write(&detached, "a.txt", "one\n");
    git(&detached, &["add", "a.txt"]);
    git(&detached, &["commit", "-q", "-m", "first"]);
    git(&detached, &["checkout", "-q", "--detach"]);

    // A fresh repository has a branch name before its first commit.
    let empty = root.join("new");
    std::fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q"]);
    // Not a repository: left out.
    std::fs::create_dir_all(root.join("notes")).unwrap();

    let b = dine_guest::git::branches(&root);
    assert_eq!(b.get("api").map(String::as_str), Some("main"));
    assert_eq!(b.get("web").map(String::as_str), Some("feature/login"));
    assert_eq!(b.get("new").map(String::as_str), Some("main"));
    let sha = b.get("docs").unwrap();
    assert!(
        sha.len() >= 7 && sha.bytes().all(|c| c.is_ascii_hexdigit()),
        "{sha}"
    );
    assert!(!b.contains_key("notes"));
}
