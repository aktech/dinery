//! `dine profile import`: the Claude Code plugins this machine has enabled,
//! with where they came from, their exact version and their files.

use dine::plugin_import::{collect, removed, resolve, with_added};
use dine_proto::profile::{FileRef, Profile, ProfileChange};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn put(h: &Path, p: &str, b: &[u8]) {
    let f = h.join(p);
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(f, b).unwrap();
}

fn put_json(h: &Path, p: &str, v: Value) {
    put(h, p, &serde_json::to_vec(&v).unwrap());
}

#[test]
fn enabled_plugins_come_with_their_marketplace_version_and_files() {
    let h = std::env::temp_dir().join(format!("dine-plugin-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    let hs = h.to_str().unwrap();
    let cache = format!("{hs}/.claude/plugins/cache/fixmk/hello/1.0.0");
    let market = format!("{hs}/.claude/plugins/marketplaces/fixmk");
    put_json(
        &h,
        ".claude/settings.json",
        json!({"enabledPlugins": {"hello@fixmk": true, "off@fixmk": false, "gone@fixmk": true}}),
    );
    let entry = |name: &str, version: &str| {
        json!([{
            "scope": "user",
            "installPath": format!("{hs}/.claude/plugins/cache/fixmk/{name}/{version}"),
            "version": version,
            "installedAt": "2026-01-01T00:00:00.000Z",
            "lastUpdated": "2026-02-01T00:00:00.000Z",
            "gitCommitSha": "0123456789abcdef0123456789abcdef01234567",
        }])
    };
    put_json(
        &h,
        ".claude/plugins/installed_plugins.json",
        json!({"version": 2, "plugins": {"hello@fixmk": entry("hello", "1.0.0"), "off@fixmk": entry("off", "2.0.0")}}),
    );
    put_json(
        &h,
        ".claude/plugins/known_marketplaces.json",
        json!({"fixmk": {
            "source": {"source": "github", "repo": "example/fixmk"},
            "installLocation": market,
            "lastUpdated": "2026-01-01T00:00:00.000Z",
        }}),
    );
    put_json(
        &h,
        ".claude/plugins/marketplaces/fixmk/.claude-plugin/marketplace.json",
        json!({
            "name": "fixmk",
            "owner": {"name": "Alice"},
            "plugins": [
                {"name": "hello", "description": "Says hello", "source": "./plugins/hello"},
                {"name": "off", "source": "./plugins/off"},
            ],
        }),
    );
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/1.0.0/.claude-plugin/plugin.json",
        br#"{"name":"hello","version":"1.0.0"}"#,
    );
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/1.0.0/skills/hello/SKILL.md",
        b"Say hello.",
    );
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/1.0.0/hooks/run.sh",
        b"#!/bin/sh\n",
    );
    std::fs::set_permissions(
        format!("{cache}/hooks/run.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/1.0.0/assets/logo.png",
        b"\x89PNG\x00\xff",
    );
    // Claude Code's own bookkeeping, and a repository's history.
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/1.0.0/.in_use/4242",
        b"",
    );
    put(
        &h,
        &format!(".claude/plugins/cache/fixmk/hello/1.0.0/{}/config", ".git"),
        b"[core]",
    );
    std::os::unix::fs::symlink("/etc/passwd", format!("{cache}/passwd")).unwrap();

    // Named ones only, enabled or not: off@fixmk is installed but not named.
    let found = collect(&h, &["hello@fixmk", "gone@fixmk"]);
    let plugins = &found.plugins;
    assert_eq!(
        plugins.plugins.keys().collect::<Vec<_>>(),
        ["hello@fixmk"],
        "named and installed only"
    );
    let p = &plugins.plugins["hello@fixmk"];
    assert_eq!(p.version, "1.0.0");
    assert_eq!(
        p.git_commit.as_deref(),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
    assert_eq!(p.installed_at.as_deref(), Some("2026-02-01T00:00:00.000Z"));
    assert_eq!(p.entry["description"], "Says hello");
    assert_eq!(p.executables.iter().collect::<Vec<_>>(), ["hooks/run.sh"]);
    let m = &plugins.marketplaces["fixmk"];
    assert_eq!(
        m.source,
        json!({"source": "github", "repo": "example/fixmk"})
    );
    assert_eq!(m.owner, Some(json!({"name": "Alice"})));
    let root = ".claude/plugins/marketplaces/fixmk/hello";
    assert_eq!(
        found.files.keys().cloned().collect::<Vec<_>>(),
        [
            format!("{root}/.claude-plugin/plugin.json"),
            format!("{root}/assets/logo.png"),
            format!("{root}/hooks/run.sh"),
            format!("{root}/skills/hello/SKILL.md"),
        ]
    );
    assert_eq!(
        found.files[&format!("{root}/skills/hello/SKILL.md")],
        b"Say hello."
    );
    assert_eq!(
        found.files[&format!("{root}/assets/logo.png")],
        b"\x89PNG\x00\xff"
    );
    let skipped = found.skipped.join("\n");
    for s in ["gone@fixmk", "passwd"] {
        assert!(skipped.contains(s), "{s} should be reported: {skipped}");
    }
    // What it found makes a valid profile.
    dine_proto::profile::Profile::default()
        .apply(
            dine_proto::profile::ProfileChange::SetPlugins {
                plugins: found.plugins.clone(),
                files: found
                    .files
                    .iter()
                    .map(|(p, b)| (p.clone(), dine_proto::profile::FileRef::of(b)))
                    .collect(),
            },
            1,
            "m",
        )
        .unwrap();
    std::fs::remove_dir_all(&h).unwrap();
}

#[test]
fn a_marketplace_without_a_manifest_still_brings_its_plugin() {
    let h = std::env::temp_dir().join(format!("dine-plugin-import-nm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    let hs = h.to_str().unwrap();
    put_json(
        &h,
        ".claude/settings.json",
        json!({"enabledPlugins": {"hello@fixmk": true}}),
    );
    put_json(
        &h,
        ".claude/plugins/installed_plugins.json",
        json!({"version": 2, "plugins": {"hello@fixmk": [{
            "scope": "user",
            "installPath": format!("{hs}/.claude/plugins/cache/fixmk/hello/4.8.0"),
            "version": "4.8.0",
        }]}}),
    );
    put_json(
        &h,
        ".claude/plugins/known_marketplaces.json",
        json!({"fixmk": {
            "source": {"source": "directory", "path": format!("{hs}/src/fixmk")},
            "installLocation": format!("{hs}/src/fixmk"),
        }}),
    );
    put(
        &h,
        ".claude/plugins/cache/fixmk/hello/4.8.0/skills/hello/SKILL.md",
        b"Say hello.",
    );
    let found = collect(&h, &["hello@fixmk"]);
    assert_eq!(
        found.plugins.plugins["hello@fixmk"].entry,
        json!({"name": "hello"})
    );
    assert_eq!(found.files.len(), 1);
    std::fs::remove_dir_all(&h).unwrap();
}

/// A plugin named without its marketplace is found among those installed,
/// and a name two marketplaces share must be spelled out.
#[test]
fn a_plugin_name_resolves_to_the_one_installed_plugin_of_that_name() {
    let h = std::env::temp_dir().join(format!("dine-plugin-resolve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    let one = json!([{"scope": "user", "installPath": "/x", "version": "1.0.0"}]);
    put_json(
        &h,
        ".claude/plugins/installed_plugins.json",
        json!({"version": 2, "plugins": {"hello@one": one, "twin@one": one, "twin@two": one}}),
    );
    assert_eq!(resolve(&h, "hello").unwrap(), "hello@one");
    assert_eq!(resolve(&h, "twin@two").unwrap(), "twin@two");
    assert!(resolve(&h, "twin").unwrap_err().contains("twin@one"));
    assert!(resolve(&h, "nope").is_err());
    std::fs::remove_dir_all(&h).unwrap();
}

fn plugin_profile(ids: &[&str]) -> Profile {
    let mut p = Profile::default();
    for id in ids {
        let (name, market) = id.split_once('@').unwrap();
        let mut found = dine::plugin_import::Found::default();
        found.plugins.marketplaces.insert(
            market.into(),
            dine_proto::plugins::Marketplace {
                source: json!({"source": "github", "repo": format!("example/{market}")}),
                owner: None,
            },
        );
        found.plugins.plugins.insert(
            id.to_string(),
            dine_proto::plugins::Plugin {
                version: "1.0.0".into(),
                git_commit: None,
                entry: json!({"name": name}),
                executables: Default::default(),
                installed_at: None,
            },
        );
        found.files.insert(
            format!(".claude/plugins/marketplaces/{market}/{name}/SKILL.md"),
            id.as_bytes().to_vec(),
        );
        let (plugins, mut files) = with_added(&p, &found);
        files.extend(
            found
                .files
                .iter()
                .map(|(path, b)| (path.clone(), FileRef::of(b))),
        );
        p = p
            .apply(ProfileChange::SetPlugins { plugins, files }, 1, "m")
            .unwrap();
    }
    p
}

/// Sandboxes get the plugins the person added, one by one, and nothing
/// else: adding keeps the others, removing drops the plugin, its files and
/// a marketplace nothing else comes from.
#[test]
fn adding_and_removing_a_plugin_leaves_the_others_as_they_were() {
    let p = plugin_profile(&["hello@one", "review@two", "lint@two"]);
    assert_eq!(
        p.plugins.plugins.keys().collect::<Vec<_>>(),
        ["hello@one", "lint@two", "review@two"]
    );
    assert_eq!(p.files.len(), 3);

    let (plugins, files) = removed(&p, "hello@one").unwrap();
    let p = p
        .apply(ProfileChange::SetPlugins { plugins, files }, 2, "m")
        .unwrap();
    assert_eq!(
        p.plugins.plugins.keys().collect::<Vec<_>>(),
        ["lint@two", "review@two"]
    );
    assert_eq!(p.plugins.marketplaces.keys().collect::<Vec<_>>(), ["two"]);
    assert_eq!(
        p.files.keys().collect::<Vec<_>>(),
        [
            ".claude/plugins/marketplaces/two/lint/SKILL.md",
            ".claude/plugins/marketplaces/two/review/SKILL.md"
        ]
    );
    assert!(removed(&p, "hello@one").is_none());
}

/// Adding a plugin again replaces its files: none of the old copy's stay.
#[test]
fn adding_a_plugin_again_drops_its_old_files() {
    let p = plugin_profile(&["hello@one"]);
    let mut p2 = p.clone();
    p2.files.insert(
        ".claude/plugins/marketplaces/one/hello/old.md".into(),
        FileRef::of(b"old"),
    );
    let found = dine::plugin_import::Found {
        plugins: p.plugins.clone(),
        ..Default::default()
    };
    let (_, kept) = with_added(&p2, &found);
    assert!(kept.is_empty(), "{kept:?}");
}
