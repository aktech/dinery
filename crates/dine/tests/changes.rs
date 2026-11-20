//! What a guest reports about a project's changes is clipped before any
//! client sees it.

use dine::model::sanitize_changes;
use dine_proto::changes::{
    ChangedFile, Commit, FileStatus, MAX_COMMITS, MAX_FILES, ProjectChanges,
};

fn file(path: String) -> ChangedFile {
    ChangedFile {
        path,
        status: FileStatus::Modified,
        from: Some("x".repeat(10_000)),
        added: Some(1),
        removed: Some(0),
    }
}

#[test]
fn a_flood_from_the_guest_is_clipped_to_what_a_screen_can_use() {
    let commit = Commit {
        hash: "h".repeat(5_000),
        subject: "s".repeat(5_000),
        author: "a".repeat(5_000),
        time: 1,
        pushed: true,
    };
    let reported = ProjectChanges {
        name: "something-else".into(),
        branch: Some("b".repeat(5_000)),
        upstream: Some("u".repeat(5_000)),
        ahead: 3,
        behind: 0,
        files: (0..MAX_FILES + 50)
            .map(|i| file(format!("{i}-{}", "p".repeat(5_000))))
            .collect(),
        more_files: false,
        commits: vec![commit; MAX_COMMITS + 5],
    };
    let c = sanitize_changes(reported, "Hello-World");
    assert_eq!(
        c.name, "Hello-World",
        "the project is the one dined asked about"
    );
    assert_eq!(c.files.len(), MAX_FILES);
    assert!(c.more_files);
    assert_eq!(c.commits.len(), MAX_COMMITS);
    assert!(
        c.files
            .iter()
            .all(|f| f.path.len() < 1100 && f.from.as_ref().unwrap().len() < 1100)
    );
    assert!(
        c.commits
            .iter()
            .all(|k| k.hash.len() <= 64 && k.subject.len() < 600 && k.author.len() < 300)
    );
    assert!(c.branch.unwrap().len() < 300 && c.upstream.unwrap().len() < 300);
    assert_eq!(c.ahead, 3);
}
