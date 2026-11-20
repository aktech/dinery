//! `dine profile plugins add`: a Claude Code plugin installed on this
//! machine, with its marketplace's source, the exact version and commit
//! `installed_plugins.json` records, and the files of that installed copy.
//!
//! Sandboxes get only the plugins added this way, not everything enabled
//! here: a plugin made for sessions with a person at the keyboard (one
//! that insists on asking questions first, say) stalls an agent that runs
//! alone.

use dine_proto::plugins::{MARKETPLACES, Marketplace, Plugin, Plugins, split_id};
use dine_proto::profile::{FileRef, MAX_FILE, Profile, allowed_path};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Folders of an installed plugin that are not part of it: Claude Code's
/// note of which sessions use it, and a repository's history.
const NOT_PLUGIN: &[&str] = &[".in_use", ".git"];

#[derive(Debug, Default)]
pub struct Found {
    pub plugins: Plugins,
    /// Files by path relative to the agent's home.
    pub files: BTreeMap<String, Vec<u8>>,
    /// A line for each plugin or file left out and why.
    pub skipped: Vec<String>,
}

fn read_json(home: &Path, rel: &str) -> Value {
    std::fs::read(home.join(rel))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The id of the installed plugin `name` names: `name` itself when it has
/// a marketplace (`hello@example`), otherwise the one installed plugin
/// called that.
pub fn resolve(home: &Path, name: &str) -> Result<String, String> {
    let installed = read_json(home, ".claude/plugins/installed_plugins.json");
    let ids = installed["plugins"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys());
    pick(ids, name).map_err(|e| e.unwrap_or_else(|| format!("no plugin {name} is installed here")))
}

/// The one of `ids` that `name` names, as [`resolve`] does. `Err(None)`:
/// none does.
pub fn pick<'a>(
    ids: impl Iterator<Item = &'a String>,
    name: &str,
) -> Result<String, Option<String>> {
    let matching: Vec<&str> = ids
        .filter(|id| match name.contains('@') {
            true => *id == name,
            false => id.split_once('@').is_some_and(|(n, _)| n == name),
        })
        .map(String::as_str)
        .collect();
    match matching.as_slice() {
        [one] => Ok((*one).to_owned()),
        [] => Err(None),
        many => Err(Some(format!(
            "{name} could be {}; name one",
            many.join(" or ")
        ))),
    }
}

/// The plugins `ids` as installed for the user on this machine.
pub fn collect(home: &Path, ids: &[&str]) -> Found {
    let mut f = Found::default();
    let settings = read_json(home, ".claude/settings.json");
    let installed = read_json(home, ".claude/plugins/installed_plugins.json");
    let known = read_json(home, ".claude/plugins/known_marketplaces.json");
    for id in ids {
        let id = &id.to_string();
        let Some((name, market)) = split_id(id) else {
            f.skipped
                .push(format!("plugin {id}: not a plugin id dine can carry"));
            continue;
        };
        let Some(inst) = installed["plugins"][id]
            .as_array()
            .and_then(|l| l.iter().find(|e| e["scope"] == "user"))
        else {
            f.skipped
                .push(format!("plugin {id}: not installed for the user"));
            continue;
        };
        let (Some(path), Some(version)) = (inst["installPath"].as_str(), inst["version"].as_str())
        else {
            f.skipped.push(format!(
                "plugin {id}: installed_plugins.json has no path or version"
            ));
            continue;
        };
        let m = &known[market];
        let source = match &m["source"] {
            Value::Object(_) => m["source"].clone(),
            _ => settings["extraKnownMarketplaces"][market]["source"].clone(),
        };
        if !source.is_object() {
            f.skipped
                .push(format!("plugin {id}: marketplace {market} is not known"));
            continue;
        }
        let manifest: Value = m["installLocation"]
            .as_str()
            .and_then(|l| std::fs::read(Path::new(l).join(".claude-plugin/marketplace.json")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let entry = manifest["plugins"]
            .as_array()
            .and_then(|l| l.iter().find(|e| e["name"] == name))
            .cloned()
            .unwrap_or_else(|| json!({"name": name}));
        let root = format!("{MARKETPLACES}{market}/{name}");
        let mut plugin = Plugin {
            version: version.to_owned(),
            git_commit: inst["gitCommitSha"].as_str().map(str::to_owned),
            entry,
            executables: Default::default(),
            installed_at: inst["lastUpdated"]
                .as_str()
                .or(inst["installedAt"].as_str())
                .map(str::to_owned),
        };
        let mut files = BTreeMap::new();
        if let Err(e) = walk(
            Path::new(path),
            "",
            &root,
            &mut files,
            &mut plugin,
            &mut f.skipped,
        ) {
            f.skipped.push(format!("plugin {id}: reading {path}: {e}"));
            continue;
        }
        f.files.extend(files);
        f.plugins.marketplaces.insert(
            market.to_owned(),
            Marketplace {
                source,
                owner: manifest.get("owner").cloned(),
            },
        );
        f.plugins.plugins.insert(id.clone(), plugin);
    }
    f
}

/// The profile's plugins with `found`'s added, and the files of the
/// profile's other plugins to keep. A plugin added again loses its old
/// files; the caller adds `found`'s.
pub fn with_added(p: &Profile, found: &Found) -> (Plugins, BTreeMap<String, FileRef>) {
    let mut plugins = p.plugins.clone();
    plugins
        .marketplaces
        .extend(found.plugins.marketplaces.clone());
    plugins.plugins.extend(found.plugins.plugins.clone());
    let files = p
        .files
        .iter()
        .filter(|(path, _)| {
            p.plugins
                .owner_of(path)
                .is_some_and(|id| !found.plugins.plugins.contains_key(id))
        })
        .map(|(path, f)| (path.clone(), f.clone()))
        .collect();
    (plugins, files)
}

/// The profile's plugins without `id`, and the files of those left;
/// `None` when it has no such plugin.
pub fn removed(p: &Profile, id: &str) -> Option<(Plugins, BTreeMap<String, FileRef>)> {
    let mut plugins = p.plugins.clone();
    plugins.plugins.remove(id)?;
    plugins.marketplaces.retain(|m, _| {
        plugins
            .plugins
            .keys()
            .any(|id| split_id(id).is_some_and(|(_, market)| market == m))
    });
    let files = p
        .files
        .iter()
        .filter(|(path, _)| p.plugins.owner_of(path).is_some_and(|o| o != id))
        .map(|(path, f)| (path.clone(), f.clone()))
        .collect();
    Some((plugins, files))
}

/// Every file below `dir/rel` into `files` under `root`.
fn walk(
    dir: &Path,
    rel: &str,
    root: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
    plugin: &mut Plugin,
    skipped: &mut Vec<String>,
) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir.join(rel))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            skipped.push(format!("{root}/{rel}{:?}: not a UTF-8 name", e.file_name()));
            continue;
        };
        let child = format!("{rel}{name}");
        let dest = format!("{root}/{child}");
        let meta = std::fs::symlink_metadata(e.path())?;
        if meta.is_dir() {
            if !NOT_PLUGIN.contains(&name.as_str()) {
                walk(dir, &format!("{child}/"), root, files, plugin, skipped)?;
            }
            continue;
        }
        if !meta.is_file() {
            skipped.push(format!("{dest}: not a regular file"));
        } else if !allowed_path(&dest) {
            skipped.push(format!("{dest}: not an allowed path"));
        } else if meta.len() as usize > MAX_FILE {
            skipped.push(format!("{dest}: larger than {MAX_FILE} bytes"));
        } else {
            let body = std::fs::read(e.path())?;
            if meta.permissions().mode() & 0o100 != 0 {
                plugin.executables.insert(child);
            }
            files.insert(dest, body);
        }
    }
    Ok(())
}
