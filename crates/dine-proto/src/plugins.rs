//! Claude Code plugins in the agent profile: which plugins are enabled,
//! the marketplace each came from, the exact version, and where its files
//! sit in the agent's home.
//!
//! Every plugin's files sit in its own folder of its marketplace,
//! `.claude/plugins/marketplaces/<marketplace>/<plugin>/`, and the
//! marketplace's manifest in the sandbox points there, so Claude Code reads
//! the profile's copy and never fetches anything.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Where every marketplace's folder is, relative to the agent's home.
pub const MARKETPLACES: &str = ".claude/plugins/marketplaces/";
/// The most plugins one profile carries.
pub const MAX_PLUGINS: usize = 64;
/// The most bytes of one marketplace source or manifest entry, as JSON.
const MAX_JSON: usize = 16 * 1024;
/// The most folder levels of a plugin file, counted from the home.
pub const MAX_DEPTH: usize = 24;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugins {
    /// By marketplace name.
    #[serde(default)]
    pub marketplaces: BTreeMap<String, Marketplace>,
    /// By Claude Code's plugin id, `<plugin>@<marketplace>`.
    #[serde(default)]
    pub plugins: BTreeMap<String, Plugin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marketplace {
    /// Where the owner's Claude Code fetches it from, as its
    /// `known_marketplaces.json` says, e.g. `{"source": "github", "repo": ...}`.
    pub source: Value,
    /// The `owner` of its manifest, if it had one.
    #[serde(default)]
    pub owner: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plugin {
    pub version: String,
    /// The commit it was installed from, when Claude Code recorded one.
    #[serde(default)]
    pub git_commit: Option<String>,
    /// Its entry in the marketplace's manifest on the owner's machine.
    pub entry: Value,
    /// Its files, relative to its folder, that are executable (hooks run
    /// some scripts directly).
    #[serde(default)]
    pub executables: BTreeSet<String>,
    /// When Claude Code last installed or updated it, as it wrote it.
    #[serde(default)]
    pub installed_at: Option<String>,
}

/// A plugin or marketplace name: letters, digits, `.`, `_` and `-`, not
/// starting with a dot.
pub fn name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `(plugin, marketplace)` of a well formed id.
pub fn split_id(id: &str) -> Option<(&str, &str)> {
    let (name, market) = id.split_once('@')?;
    (name_ok(name) && name_ok(market)).then_some((name, market))
}

/// Whether `path` lies in some plugin's folder: the shape only, not whether
/// a profile has that plugin.
pub fn plugin_file(path: &str) -> bool {
    let Some(rest) = path.strip_prefix(MARKETPLACES) else {
        return false;
    };
    let mut parts = rest.split('/');
    let (Some(market), Some(plugin), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    name_ok(market) && name_ok(plugin)
}

impl Plugins {
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty() && self.marketplaces.is_empty()
    }

    /// The folder of plugin `id`, relative to the agent's home.
    pub fn root(&self, id: &str) -> Option<String> {
        self.plugins.get(id)?;
        let (name, market) = split_id(id)?;
        Some(format!("{MARKETPLACES}{market}/{name}"))
    }

    /// The plugin whose folder holds `path`, if any.
    pub fn owner_of(&self, path: &str) -> Option<&str> {
        self.plugins.keys().map(String::as_str).find(|id| {
            self.root(id)
                .is_some_and(|r| path.strip_prefix(&r).is_some_and(|x| x.starts_with('/')))
        })
    }

    /// Checks everything plugins from anywhere must satisfy, with `files`
    /// the paths of the profile's files.
    pub fn validate<'a>(&self, files: impl Iterator<Item = &'a String>) -> Result<(), String> {
        if self.plugins.len() > MAX_PLUGINS {
            return Err(format!("a profile holds at most {MAX_PLUGINS} plugins"));
        }
        let small = |v: &Value| serde_json::to_vec(v).is_ok_and(|b| b.len() <= MAX_JSON);
        for (name, m) in &self.marketplaces {
            if !name_ok(name) {
                return Err(format!("{name:?} is not a marketplace name"));
            }
            if !m.source.is_object() || !small(&m.source) || !m.owner.as_ref().is_none_or(small) {
                return Err(format!("marketplace {name} has no usable source"));
            }
        }
        for (id, p) in &self.plugins {
            let Some((name, market)) = split_id(id) else {
                return Err(format!("{id:?} is not a plugin id"));
            };
            if !self.marketplaces.contains_key(market) {
                return Err(format!("{id} comes from no marketplace of the profile"));
            }
            if !name_ok(&p.version) {
                return Err(format!("{id} has no usable version"));
            }
            if p.git_commit
                .as_ref()
                .is_some_and(|c| c.len() > 64 || !c.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(format!("{id} has no usable commit"));
            }
            if p.installed_at.as_ref().is_some_and(|t| {
                t.len() > 40
                    || !t.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'-' | b'+')
                    })
            }) {
                return Err(format!("{id} has no usable install time"));
            }
            if !p.entry.is_object()
                || !small(&p.entry)
                || p.entry.get("name").and_then(Value::as_str) != Some(name)
            {
                return Err(format!("{id} has no usable marketplace entry"));
            }
            let root = format!("{MARKETPLACES}{market}/{name}/");
            if let Some(x) = p
                .executables
                .iter()
                .find(|x| !crate::profile::allowed_path(&format!("{root}{x}")))
            {
                return Err(format!("{id}: {x:?} is not a file of the plugin"));
            }
        }
        for f in files {
            if f.starts_with(".claude/plugins/") && self.owner_of(f).is_none() {
                return Err(format!("{f} belongs to no plugin of the profile"));
            }
        }
        Ok(())
    }
}
