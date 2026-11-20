//! Claude Code plugins in the agent profile: which ones, from which
//! marketplace, at which version, and their files.

use dine_proto::plugins::{Marketplace, Plugin, Plugins};
use dine_proto::profile::{FileRef, Profile, ProfileChange, allowed_path};
use serde_json::json;
use std::collections::BTreeMap;

fn hello() -> Plugins {
    Plugins {
        marketplaces: BTreeMap::from([(
            "fixmk".into(),
            Marketplace {
                source: json!({"source": "github", "repo": "example/fixmk"}),
                owner: Some(json!({"name": "Alice"})),
            },
        )]),
        plugins: BTreeMap::from([(
            "hello@fixmk".into(),
            Plugin {
                version: "1.0.0".into(),
                git_commit: Some("0123456789abcdef0123456789abcdef01234567".into()),
                entry: json!({"name": "hello", "source": "./"}),
                executables: ["hooks/run.sh".into()].into(),
                installed_at: Some("2026-01-01T00:00:00.000Z".into()),
            },
        )]),
    }
}

fn files(paths: &[&str]) -> BTreeMap<String, FileRef> {
    paths
        .iter()
        .map(|p| (p.to_string(), FileRef::of(b"x")))
        .collect()
}

fn texts(paths: &[&str]) -> BTreeMap<String, String> {
    paths.iter().map(|p| (p.to_string(), "x".into())).collect()
}

fn set(p: &Profile, plugins: Plugins, paths: &[&str]) -> Result<Profile, String> {
    p.apply(
        ProfileChange::SetPlugins {
            plugins,
            files: files(paths),
        },
        100,
        "m1",
    )
    .map_err(|e| e.to_string())
}

#[test]
fn a_plugin_keeps_its_files_in_its_own_folder_of_its_marketplace() {
    let p = hello();
    assert_eq!(
        p.root("hello@fixmk").as_deref(),
        Some(".claude/plugins/marketplaces/fixmk/hello")
    );
    let deep = ".claude/plugins/marketplaces/fixmk/hello/skills/a/b/c/d/e/f/SKILL.md";
    let got = set(
        &Profile::default(),
        p,
        &[
            ".claude/plugins/marketplaces/fixmk/hello/.claude-plugin/plugin.json",
            deep,
        ],
    )
    .unwrap();
    assert!(got.files.contains_key(deep));
    assert_eq!(got.plugins, hello());
    assert!(allowed_path(deep));
}

#[test]
fn plugin_files_outside_an_enabled_plugin_and_bad_names_are_refused() {
    let base = Profile::default();
    for stray in [
        ".claude/plugins/marketplaces/fixmk/other/SKILL.md",
        ".claude/plugins/marketplaces/fixmk/.claude-plugin/marketplace.json",
        ".claude/plugins/installed_plugins.json",
        ".claude/plugins/known_marketplaces.json",
        ".claude/plugins/marketplaces/fixmk/hello/../../x",
    ] {
        assert!(set(&base, hello(), &[stray]).is_err(), "{stray}");
    }
    let mut no_marketplace = hello();
    no_marketplace.marketplaces.clear();
    assert!(set(&base, no_marketplace, &[]).is_err());
    for id in [
        "hello",
        "../x@fixmk",
        "hello@.fixmk",
        "hel lo@fixmk",
        "@fixmk",
    ] {
        let mut bad = hello();
        let p = bad.plugins.remove("hello@fixmk").unwrap();
        bad.plugins.insert(id.into(), p);
        assert!(set(&base, bad, &[]).is_err(), "{id}");
    }
    let mut bad_exe = hello();
    bad_exe
        .plugins
        .get_mut("hello@fixmk")
        .unwrap()
        .executables
        .insert("../../../.bashrc".into());
    assert!(set(&base, bad_exe, &[]).is_err());
    // A plain file put cannot sneak plugin files in either.
    let put = base.apply(
        ProfileChange::PutFiles {
            files: texts(&[".claude/plugins/marketplaces/fixmk/hello/SKILL.md"]),
        },
        100,
        "m1",
    );
    assert!(put.is_err());
}

#[test]
fn setting_plugins_replaces_every_plugin_file_and_keeps_the_rest() {
    let start = Profile {
        files: files(&[".claude/CLAUDE.md"]),
        ..Profile::default()
    };
    let one = set(
        &start,
        hello(),
        &[
            ".claude/plugins/marketplaces/fixmk/hello/a.md",
            ".claude/plugins/marketplaces/fixmk/hello/b.md",
        ],
    )
    .unwrap();
    let two = set(
        &one,
        hello(),
        &[".claude/plugins/marketplaces/fixmk/hello/b.md"],
    )
    .unwrap();
    assert_eq!(
        two.files.keys().collect::<Vec<_>>(),
        [
            ".claude/CLAUDE.md",
            ".claude/plugins/marketplaces/fixmk/hello/b.md"
        ]
    );
    let none = set(&two, Plugins::default(), &[]).unwrap();
    assert_eq!(none.files.keys().collect::<Vec<_>>(), [".claude/CLAUDE.md"]);
    assert!(none.plugins.plugins.is_empty());
}
