//! The profile's Claude Code plugins, written where Claude Code finds them
//! installed and enabled, beside whatever the agent set up itself.

use dine_proto::plugins::{Marketplace, Plugin, Plugins};
use dine_proto::profile::{FileRef, Profile, sha256_hex};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let h = std::env::temp_dir().join(format!("dine-plugins-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&h).unwrap();
    h
}

const ROOT: &str = ".claude/plugins/marketplaces/fixmk/hello";
const SKILL: &[u8] = b"Say hello.";
const HOOK: &[u8] = b"#!/bin/sh\n";

/// Writes `p` with every file's contents at hand.
fn apply(h: &Path, p: &Profile) -> std::io::Result<()> {
    let contents = [SKILL, HOOK]
        .iter()
        .map(|b| (sha256_hex(b), b.to_vec()))
        .collect();
    dine_guest::profile::apply(h, p, &contents)
}

fn with_hello(source: Value) -> Profile {
    let plugins = Plugins {
        marketplaces: BTreeMap::from([(
            "fixmk".into(),
            Marketplace {
                source,
                owner: Some(json!({"name": "Alice"})),
            },
        )]),
        plugins: BTreeMap::from([(
            "hello@fixmk".into(),
            Plugin {
                version: "1.0.0".into(),
                git_commit: Some("0123456789abcdef0123456789abcdef01234567".into()),
                entry: json!({
                    "name": "hello",
                    "description": "Says hello",
                    "source": {"source": "url", "url": "https://example.com/hello.git"}
                }),
                executables: ["hooks/run.sh".into()].into(),
                installed_at: Some("2026-01-01T00:00:00.000Z".into()),
            },
        )]),
    };
    Profile {
        files: BTreeMap::from([
            (format!("{ROOT}/skills/hello/SKILL.md"), FileRef::of(SKILL)),
            (format!("{ROOT}/hooks/run.sh"), FileRef::of(HOOK)),
        ]),
        plugins,
        ..Profile::default()
    }
}

fn read(h: &Path, path: &str) -> Value {
    serde_json::from_slice(&std::fs::read(h.join(path)).unwrap()).unwrap()
}

fn write(h: &Path, path: &str, v: Value) {
    let p = h.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, serde_json::to_vec(&v).unwrap()).unwrap();
}

#[test]
fn a_plugin_arrives_installed_enabled_and_pinned_to_the_profiles_copy() {
    let h = home();
    apply(
        &h,
        &with_hello(json!({"source": "github", "repo": "example/fixmk"})),
    )
    .unwrap();
    let root = h.join(ROOT);
    let installed = read(&h, ".claude/plugins/installed_plugins.json");
    assert_eq!(installed["version"], 2);
    assert_eq!(
        installed["plugins"]["hello@fixmk"],
        json!([{
            "scope": "user",
            "installPath": root.to_str().unwrap(),
            "version": "1.0.0",
            "installedAt": "2026-01-01T00:00:00.000Z",
            "lastUpdated": "2026-01-01T00:00:00.000Z",
            "gitCommitSha": "0123456789abcdef0123456789abcdef01234567",
        }])
    );
    let known = read(&h, ".claude/plugins/known_marketplaces.json");
    assert_eq!(
        known["fixmk"]["source"],
        json!({"source": "github", "repo": "example/fixmk"})
    );
    assert_eq!(
        known["fixmk"]["installLocation"],
        h.join(".claude/plugins/marketplaces/fixmk")
            .to_str()
            .unwrap()
    );
    assert_eq!(known["fixmk"]["autoUpdate"], false, "never fetches anew");
    // The manifest points at the profile's copy, not at where it came from.
    let manifest = read(
        &h,
        ".claude/plugins/marketplaces/fixmk/.claude-plugin/marketplace.json",
    );
    assert_eq!(manifest["name"], "fixmk");
    assert_eq!(manifest["owner"], json!({"name": "Alice"}));
    assert_eq!(
        manifest["plugins"],
        json!([{"name": "hello", "description": "Says hello", "source": "./hello", "version": "1.0.0"}])
    );
    assert_eq!(
        read(&h, ".claude/settings.json")["enabledPlugins"],
        json!({"hello@fixmk": true})
    );
    assert_eq!(
        std::fs::read_to_string(root.join("skills/hello/SKILL.md")).unwrap(),
        "Say hello."
    );
    let mode = std::fs::metadata(root.join("hooks/run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111, "hooks run it directly");
}

#[test]
fn a_marketplace_from_a_folder_of_the_owners_machine_points_at_its_copy() {
    let h = home();
    apply(
        &h,
        &with_hello(json!({"source": "directory", "path": "/home/alice/mk"})),
    )
    .unwrap();
    let known = read(&h, ".claude/plugins/known_marketplaces.json");
    let here = h.join(".claude/plugins/marketplaces/fixmk");
    assert_eq!(
        known["fixmk"]["source"],
        json!({"source": "directory", "path": here.to_str().unwrap()})
    );
}

#[test]
fn the_agents_own_settings_and_plugins_stay_and_dropped_plugins_go() {
    let h = home();
    write(
        &h,
        ".claude/settings.json",
        json!({"model": "opus", "enabledPlugins": {"mine@local": true, "hello@fixmk": false}}),
    );
    write(
        &h,
        ".claude/plugins/installed_plugins.json",
        json!({"version": 2, "plugins": {"mine@local": [{"scope": "user", "installPath": "/x"}]}}),
    );
    write(
        &h,
        ".claude/plugins/known_marketplaces.json",
        json!({"local": {"source": {"source": "directory", "path": "/x"}, "installLocation": "/x"}}),
    );
    apply(
        &h,
        &with_hello(json!({"source": "github", "repo": "example/fixmk"})),
    )
    .unwrap();
    let settings = read(&h, ".claude/settings.json");
    assert_eq!(settings["model"], "opus");
    assert_eq!(
        settings["enabledPlugins"],
        json!({"mine@local": true, "hello@fixmk": true})
    );
    assert!(read(&h, ".claude/plugins/installed_plugins.json")["plugins"]["mine@local"].is_array());
    assert!(read(&h, ".claude/plugins/known_marketplaces.json")["local"].is_object());

    // The profile drops it: only what the profile put there goes.
    apply(&h, &Profile::default()).unwrap();
    let settings = read(&h, ".claude/settings.json");
    assert_eq!(settings["enabledPlugins"], json!({"mine@local": true}));
    let installed = read(&h, ".claude/plugins/installed_plugins.json");
    assert_eq!(
        installed["plugins"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["mine@local"]
    );
    let known = read(&h, ".claude/plugins/known_marketplaces.json");
    assert_eq!(
        known.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["local"]
    );
    assert!(!h.join(ROOT).join("skills/hello/SKILL.md").exists());
    assert!(
        !h.join(".claude/plugins/marketplaces/fixmk/.claude-plugin/marketplace.json")
            .exists()
    );
}

#[test]
fn settings_the_agent_broke_are_left_alone() {
    let h = home();
    std::fs::create_dir_all(h.join(".claude")).unwrap();
    std::fs::write(h.join(".claude/settings.json"), "{ not json").unwrap();
    apply(
        &h,
        &with_hello(json!({"source": "github", "repo": "example/fixmk"})),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(h.join(".claude/settings.json")).unwrap(),
        "{ not json"
    );
    assert!(h.join(".claude/plugins/installed_plugins.json").exists());
}
