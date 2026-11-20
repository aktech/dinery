use dine::projects::{ProjectError, clone_argv, github_repo, project_name, valid_branch};

#[test]
fn names_come_from_the_last_url_segment() {
    for (url, name) in [
        ("https://github.com/octocat/Hello-World", "Hello-World"),
        ("https://github.com/octocat/Hello-World.git", "Hello-World"),
        ("https://github.com/octocat/Hello-World/", "Hello-World"),
        ("https://gitlab.example.com/a/b/c_d.e", "c_d.e"),
    ] {
        assert_eq!(project_name(url).unwrap(), name, "{url}");
    }
}

#[test]
fn only_https_urls_without_tricks_are_accepted() {
    for url in [
        "--upload-pack=touch /tmp/x",
        "file:///etc",
        "ssh://github.com/a/b",
        "git@github.com:a/b.git",
        "https://github.com/a/..",
        "https://github.com/a/.git",
        "https://",
        "https://github.com/a/b c",
        "https://github.com/a/b\nc",
        "ext::sh -c touch% /tmp/pwned",
    ] {
        assert!(
            matches!(project_name(url), Err(ProjectError::BadUrl(_))),
            "{url:?} accepted"
        );
    }
}

#[test]
fn a_branch_to_check_out_is_a_plain_git_branch_name() {
    for b in [
        "main",
        "fix/login-form",
        "release-1.2",
        "octocat/patch-1",
        "a_b",
    ] {
        assert!(valid_branch(b), "{b:?} refused");
    }
    for b in [
        "",
        "-x",
        "--upload-pack=x",
        "a..b",
        "a b",
        "a\nb",
        "a~1",
        "a^",
        "a:b",
        "a?",
        "a*",
        "a[",
        "a\\b",
        "/a",
        "a/",
        "a//b",
        "a.lock",
        "a/.b",
        ".a",
        "@",
        "a@{1}",
    ] {
        assert!(!valid_branch(b), "{b:?} accepted");
    }
    assert!(!valid_branch(&"x".repeat(256)));
}

#[test]
fn a_project_cloned_from_github_names_its_repository() {
    assert_eq!(
        github_repo("https://github.com/acme/widget").as_deref(),
        Some("acme/widget")
    );
    assert_eq!(
        github_repo("https://github.com/acme/widget.git").as_deref(),
        Some("acme/widget")
    );
    assert_eq!(
        github_repo("https://github.com/acme/widget/").as_deref(),
        Some("acme/widget")
    );
    assert_eq!(github_repo("https://gitlab.example.com/acme/widget"), None);
    assert_eq!(github_repo("https://github.com/acme"), None);
    assert_eq!(github_repo("https://github.com/acme/widget/tree/x"), None);
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "alice")
        .env("GIT_AUTHOR_EMAIL", "alice@example.com")
        .env("GIT_COMMITTER_NAME", "alice")
        .env("GIT_COMMITTER_EMAIL", "alice@example.com")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn a_project_cloned_on_a_branch_pushes_to_that_branch() {
    let t = &std::env::temp_dir().join(format!("dine-clone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(t);
    std::fs::create_dir_all(t).unwrap();
    let remote = t.join("remote.git");
    git(
        t,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            remote.to_str().unwrap(),
        ],
    );
    let seed = t.join("seed");
    git(
        t,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            seed.to_str().unwrap(),
        ],
    );
    git(&seed, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(
        &seed,
        &["push", "-q", "origin", "HEAD:main", "HEAD:fix/flaky"],
    );

    let work = t.join("work");
    let argv = clone_argv(
        remote.to_str().unwrap(),
        Some("fix/flaky"),
        work.to_str().unwrap(),
    );
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    assert_eq!(argv[0], "git");
    git(t, &argv[1..]);

    assert_eq!(
        git(&work, &["symbolic-ref", "--short", "HEAD"]),
        "fix/flaky"
    );
    assert_eq!(
        git(&work, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/fix/flaky"
    );
    // A bare `git push`, with no config of the person's, lands on the pull request's branch.
    git(&work, &["commit", "-q", "--allow-empty", "-m", "agent"]);
    git(&work, &["push", "-q"]);
    assert_eq!(
        git(&remote, &["log", "-1", "--format=%s", "fix/flaky"]),
        "agent"
    );
    assert_eq!(git(&remote, &["log", "-1", "--format=%s", "main"]), "first");
    std::fs::remove_dir_all(t).unwrap();
}
