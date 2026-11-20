#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProjectError {
    #[error("{0:?} is not a repository URL dine accepts: use https://host/owner/repo")]
    BadUrl(String),
}

/// The directory name for a repository under `/workspace`. Accepts only
/// plain `https://` URLs, so git's `ext::`, `file://` and option-shaped
/// arguments never reach `git clone`.
pub fn project_name(url: &str) -> Result<String, ProjectError> {
    let bad = || ProjectError::BadUrl(url.to_owned());
    let rest = url.strip_prefix("https://").ok_or_else(bad)?;
    if !url.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(bad());
    }
    let mut parts = rest.trim_end_matches('/').split('/');
    parts
        .next()
        .filter(|host| !host.is_empty())
        .ok_or_else(bad)?;
    let last = parts.next_back().ok_or_else(bad)?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    valid_name(name).then(|| name.to_owned()).ok_or_else(bad)
}

/// A project directory name: letters, digits, `.`, `_`, `-`, not starting with `.`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A branch name `git clone --branch` may take: git's own rules for a ref
/// name (`git check-ref-format --branch`), and never starting with `-`, so
/// it cannot be read as an option.
pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 255
        && !b.starts_with('-')
        && b != "@"
        && !b.contains("..")
        && !b.contains("@{")
        && !b.ends_with('.')
        && !b
            .bytes()
            .any(|c| c.is_ascii_control() || b" ~^:?*[\\".contains(&c))
        && b.split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
}

/// The command that clones a project into `path`. With a branch, git checks
/// it out tracking `origin/<branch>`, so the agent's plain `git push` lands
/// on that branch (a pull request's head, on the fork when it is one).
pub fn clone_argv(url: &str, branch: Option<&str>, path: &str) -> Vec<String> {
    let mut argv = vec!["git", "clone", "-q"];
    if let Some(b) = branch {
        argv.extend(["--branch", b]);
    }
    argv.extend(["--", url, path]);
    argv.into_iter().map(str::to_owned).collect()
}

/// "owner/name" of a repository cloned from https://github.com/owner/name.
pub fn github_repo(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let (owner, name) = rest.split_once('/')?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    (valid_name(owner) && valid_name(name)).then(|| format!("{owner}/{name}"))
}
