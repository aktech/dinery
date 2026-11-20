//! Finished work an agent left behind: commits on no remote and old
//! uncommitted changes, from what `dine-guest git unpushed` reports. Which
//! of it counts, how it reads on the agent, and what the agent is told.
//! dined acts on it in `daemon::leftover`.

use dine_proto::unpushed::Report;

/// Work untouched for this long counts as finished and left behind.
pub const AFTER_DEFAULT_MS: u64 = 10 * 60_000;
/// The owner hears of work still left this long after the agent was told.
pub const OWNER_AFTER_DEFAULT_MS: u64 = 30 * 60_000;

/// One piece of left-behind work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Stays the same while the work does: a new commit or change is a
    /// new finding.
    pub key: String,
    pub branch: Option<String>,
    /// For the agent: what and where.
    pub text: String,
}

fn clip(s: &str) -> String {
    crate::model::clip(s, 200)
}

/// What in `r` has been left untouched for `after_ms` by `now_ms`. A
/// branch whose worktree still changes is still being worked on.
pub fn findings(r: &Report, now_ms: u64, after_ms: u64) -> Vec<Finding> {
    let old = |t: u64| now_ms.saturating_sub(t) >= after_ms;
    let mut out = Vec::new();
    for repo in &r.repos {
        let name = clip(&repo.name);
        for b in &repo.branches {
            let busy = b.worktree.as_ref().is_some_and(|wt| {
                repo.dirty
                    .iter()
                    .any(|d| &d.worktree == wt && !old(d.newest_ms))
            });
            if b.commits == 0 || !old(b.tip_ms) || busy {
                continue;
            }
            let branch = clip(&b.name);
            let commits = match b.commits {
                1 => "1 commit".to_string(),
                n => format!("{n} commits"),
            };
            let place = match &b.worktree {
                Some(wt) => format!(", in worktree {}", clip(wt)),
                None => String::new(),
            };
            out.push(Finding {
                key: format!("branch:{name}:{branch}:{}", clip(&b.tip)),
                text: format!("{name}: branch {branch} ({commits} on no remote{place})"),
                branch: Some(branch),
            });
        }
        for d in repo.dirty.iter().filter(|d| old(d.newest_ms)) {
            let files = match d.files {
                1 => "1 file".to_string(),
                n => format!("{n} files"),
            };
            out.push(Finding {
                key: format!(
                    "dirty:{name}:{}:{}:{}",
                    clip(&d.worktree),
                    d.files,
                    d.newest_ms
                ),
                text: format!(
                    "{name}: uncommitted changes in {} ({files})",
                    clip(&d.worktree)
                ),
                branch: None,
            });
        }
    }
    out
}

/// How it reads on the agent: `2 finished branches not pushed: tree-lines,
/// gh-filters; uncommitted changes in 1 place`.
pub fn summary(f: &[Finding]) -> Option<String> {
    let branches: Vec<&str> = f.iter().filter_map(|f| f.branch.as_deref()).collect();
    let dirty = f.iter().filter(|f| f.branch.is_none()).count();
    let mut parts = Vec::new();
    match branches.len() {
        0 => {}
        1 => parts.push(format!("1 finished branch not pushed: {}", branches[0])),
        n => parts.push(format!(
            "{n} finished branches not pushed: {}",
            branches.join(", ")
        )),
    }
    match dirty {
        0 => {}
        1 => parts.push("uncommitted changes in 1 place".into()),
        n => parts.push(format!("uncommitted changes in {n} places")),
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// What the agent is told, only under automatic nudges.
pub fn told(f: &[Finding]) -> String {
    let list: Vec<String> = f.iter().map(|f| format!("- {}", f.text)).collect();
    format!(
        "Note from dine: you are idle, but this sandbox holds finished work that is on no remote:\n{}\nIntegrate it now: merge or rebase each finished branch (a subagent's worktree included) into the branch you ship, commit what is uncommitted, run the tests, and push. Remove worktrees you no longer need. If a branch is abandoned on purpose, delete it. Then stop.",
        list.join("\n")
    )
}

/// What the owner hears: with automatic nudges (`told`), that the work is
/// still there after dine told the agent; without, that it is there.
pub fn owner_text(f: &[Finding], told: bool) -> String {
    let lead = match told {
        true => "Finished work is still not pushed after dine told the agent",
        false => "Finished work is not pushed; ask the agent to push it from its terminal",
    };
    format!(
        "{lead}: {}.",
        f.iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use dine_proto::unpushed::{Branch, Dirty, Repo};

    fn report() -> Report {
        Report {
            repos: vec![Repo {
                name: "dine".into(),
                path: "/workspace/dine".into(),
                branches: vec![
                    Branch {
                        name: "tree-lines".into(),
                        commits: 2,
                        tip: "a".repeat(40),
                        tip_ms: 1_000,
                        worktree: Some("/workspace/dine/.claude/worktrees/a".into()),
                    },
                    Branch {
                        name: "gh-filters".into(),
                        commits: 1,
                        tip: "b".repeat(40),
                        tip_ms: 1_000,
                        worktree: None,
                    },
                ],
                dirty: vec![Dirty {
                    worktree: "/workspace/dine".into(),
                    branch: Some("main".into()),
                    files: 3,
                    newest_ms: 1_000,
                }],
            }],
        }
    }

    #[test]
    fn old_work_counts_and_reads_plainly() {
        let f = findings(&report(), 1_000 + AFTER_DEFAULT_MS, AFTER_DEFAULT_MS);
        assert_eq!(f.len(), 3);
        assert_eq!(
            summary(&f).unwrap(),
            "2 finished branches not pushed: tree-lines, gh-filters; uncommitted changes in 1 place"
        );
        let t = told(&f);
        assert!(t.contains("branch tree-lines (2 commits on no remote, in worktree /workspace/dine/.claude/worktrees/a)"), "{t}");
        assert!(t.contains("push"));
    }

    #[test]
    fn fresh_work_and_a_worktree_still_changing_do_not_count() {
        assert!(findings(&report(), 2_000, AFTER_DEFAULT_MS).is_empty());
        let mut r = report();
        r.repos[0].dirty.push(Dirty {
            worktree: "/workspace/dine/.claude/worktrees/a".into(),
            branch: Some("tree-lines".into()),
            files: 1,
            newest_ms: AFTER_DEFAULT_MS,
        });
        let f = findings(&r, 1_000 + AFTER_DEFAULT_MS, AFTER_DEFAULT_MS);
        assert!(
            f.iter().all(|f| f.branch.as_deref() != Some("tree-lines")),
            "{f:?}"
        );
    }

    #[test]
    fn a_new_commit_is_a_new_finding() {
        let a = findings(&report(), u64::MAX / 2, 0);
        let mut r = report();
        r.repos[0].branches[0].tip = "c".repeat(40);
        let b = findings(&r, u64::MAX / 2, 0);
        assert_ne!(a[0].key, b[0].key);
        assert_eq!(a[1].key, b[1].key);
        assert_eq!(summary(&[]), None);
    }
}
