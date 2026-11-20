//! Makes the profile's Claude Code plugins installed and enabled: their
//! marketplaces in `known_marketplaces.json`, a manifest per marketplace
//! that points at the profile's copy, the plugins in
//! `installed_plugins.json`, and `enabledPlugins` in `settings.json`.
//!
//! Each file is merged: entries the agent added itself stay, and a list of
//! what dine wrote lets the next profile take out only its own.

use dine_proto::plugins::{MARKETPLACES, Plugins, split_id};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The plugin ids and marketplaces the last profile wrote.
const WROTE: &str = ".config/dine/profile-plugins.json";
const INSTALLED: &str = ".claude/plugins/installed_plugins.json";
const KNOWN: &str = ".claude/plugins/known_marketplaces.json";
const SETTINGS: &str = ".claude/settings.json";
/// Claude Code's time format, for plugins with no install time recorded.
const NO_TIME: &str = "1970-01-01T00:00:00.000Z";

#[derive(Default)]
struct Wrote {
    plugins: BTreeSet<String>,
    marketplaces: BTreeSet<String>,
}

impl Wrote {
    fn read(home: &Path) -> Wrote {
        let v: Value = std::fs::read(home.join(WROTE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let set = |k: &str| {
            v[k].as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| Some(x.as_str()?.to_owned()))
                .collect()
        };
        Wrote {
            plugins: set("plugins"),
            marketplaces: set("marketplaces"),
        }
    }
}

/// Called after the profile's files are written. `plugins` was validated
/// with them.
pub fn apply(home: &Path, plugins: &Plugins) -> io::Result<()> {
    let before = Wrote::read(home);
    if before.plugins.is_empty() && before.marketplaces.is_empty() && plugins.is_empty() {
        return Ok(());
    }
    let now = Wrote {
        plugins: plugins.plugins.keys().cloned().collect(),
        marketplaces: plugins.marketplaces.keys().cloned().collect(),
    };
    let at = |rel: &str| home.join(rel).to_string_lossy().into_owned();

    for gone in before.marketplaces.difference(&now.marketplaces) {
        remove(&home.join(format!(
            "{MARKETPLACES}{gone}/.claude-plugin/marketplace.json"
        )))?;
    }
    for (name, m) in &plugins.marketplaces {
        let entries: Vec<Value> = plugins
            .plugins
            .iter()
            .filter(|(id, _)| split_id(id).is_some_and(|(_, mk)| mk == name))
            .map(|(id, p)| {
                let mut e = p.entry.clone();
                let plugin = split_id(id).expect("validated").0;
                e["source"] = json!(format!("./{plugin}"));
                e["version"] = json!(p.version);
                e
            })
            .collect();
        let mut manifest = json!({"name": name, "plugins": entries});
        manifest["owner"] = m.owner.clone().unwrap_or(json!({"name": "dine"}));
        write_json(
            &home.join(format!(
                "{MARKETPLACES}{name}/.claude-plugin/marketplace.json"
            )),
            &manifest,
        )?;
    }

    merge(home, KNOWN, |known| {
        for gone in &before.marketplaces {
            known.remove(gone);
        }
        for (name, m) in &plugins.marketplaces {
            let here = at(&format!("{MARKETPLACES}{name}"));
            // A folder of the owner's machine is this copy here.
            let source = match m.source.get("source").and_then(Value::as_str) {
                Some("directory" | "file") => json!({"source": "directory", "path": here}),
                _ => m.source.clone(),
            };
            known.insert(
                name.clone(),
                json!({
                    "source": source,
                    "installLocation": here,
                    "lastUpdated": NO_TIME,
                    "autoUpdate": false,
                }),
            );
        }
    })?;

    merge(home, INSTALLED, |installed| {
        installed.insert("version".into(), json!(2));
        let list = installed.entry("plugins").or_insert_with(|| json!({}));
        if !list.is_object() {
            *list = json!({});
        }
        let list = list.as_object_mut().expect("an object");
        for gone in &before.plugins {
            list.remove(gone);
        }
        for (id, p) in &plugins.plugins {
            let when = p.installed_at.as_deref().unwrap_or(NO_TIME);
            let mut e = json!({
                "scope": "user",
                "installPath": at(&plugins.root(id).expect("validated")),
                "version": p.version,
                "installedAt": when,
                "lastUpdated": when,
            });
            if let Some(c) = &p.git_commit {
                e["gitCommitSha"] = json!(c);
            }
            list.insert(id.clone(), json!([e]));
        }
    })?;

    merge(home, SETTINGS, |settings| {
        let on = settings
            .entry("enabledPlugins")
            .or_insert_with(|| json!({}));
        if !on.is_object() {
            *on = json!({});
        }
        let on = on.as_object_mut().expect("an object");
        for gone in &before.plugins {
            on.remove(gone);
        }
        for id in plugins.plugins.keys() {
            on.insert(id.clone(), json!(true));
        }
    })?;

    for (id, p) in &plugins.plugins {
        let root = home.join(plugins.root(id).expect("validated"));
        for x in &p.executables {
            match std::fs::set_permissions(root.join(x), std::fs::Permissions::from_mode(0o755)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
    }
    write_json(
        &home.join(WROTE),
        &json!({"plugins": now.plugins, "marketplaces": now.marketplaces}),
    )
}

/// Changes the JSON object in `rel` (a new one if there is no file). A file
/// that is not a JSON object is the agent's doing and stays as it is.
fn merge(home: &Path, rel: &str, edit: impl FnOnce(&mut Map<String, Value>)) -> io::Result<()> {
    let path = home.join(rel);
    let mut v = match std::fs::read(&path) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(Value::Object(m)) => m,
            _ => {
                eprintln!("dine-guest: left ~/{rel} alone, it is not a JSON object");
                return Ok(());
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e),
    };
    edit(&mut v);
    write_json(&path, &Value::Object(v))
}

fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn write_json(path: &Path, v: &Value) -> io::Result<()> {
    std::fs::create_dir_all(path.parent().expect("has a parent"))?;
    let tmp = path.with_extension("dine-tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    std::fs::rename(&tmp, path)
}
