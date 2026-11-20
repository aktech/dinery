//! `dine profile`: the git identity and agent files every sandbox gets, on
//! every machine of the fleet.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::profile::{FileRef, Profile, ProfileChange};
use dine_proto::{Request, Response};
use std::collections::BTreeMap;
use std::io::{Read, Write};

#[derive(Subcommand)]
pub enum ProfileCmd {
    /// Show the git identity and the files.
    Show,
    /// Set the git name and email agents commit with.
    Git {
        name: String,
        email: String,
    },
    /// Add or replace a file, e.g. .claude/CLAUDE.md. Reads FILE, or stdin.
    Put {
        path: String,
        file: Option<String>,
    },
    /// Print a file.
    Cat {
        path: String,
    },
    Rm {
        path: String,
    },
    /// Let memory agents write (CLAUDE.md and Claude Code's project memory)
    /// flow back into the profile and so to every agent. Off by default: an
    /// agent tricked by a repository could then plant notes every agent reads.
    Learn {
        #[arg(value_parser = ["on", "off"])]
        on: String,
    },
    /// Copy skills, agents, commands and prompts from your home directory,
    /// and your git identity. Your own ~/.claude/CLAUDE.md, AGENTS.md and
    /// memory are not copied: sandboxes get dine's short instructions, plus
    /// a file of yours only when you name it.
    Import {
        /// List what would be imported without changing anything.
        #[arg(long)]
        dry_run: bool,
        /// Your own instructions for Claude Code in sandboxes, read after
        /// dine's. Becomes the sandbox's ~/.claude/CLAUDE.md.
        #[arg(long, value_name = "PATH")]
        claude_md: Option<std::path::PathBuf>,
        /// Your own instructions for Codex in sandboxes. Becomes the
        /// sandbox's ~/.codex/AGENTS.md.
        #[arg(long, value_name = "PATH")]
        agents_md: Option<std::path::PathBuf>,
    },
    /// The Claude Code plugins sandboxes get: none until you add one.
    Plugins {
        #[command(subcommand)]
        cmd: PluginsCmd,
    },
}

pub async fn profile(paths: &Paths, cmd: ProfileCmd) -> anyhow::Result<()> {
    match cmd {
        ProfileCmd::Show => show(&get(paths).await?),
        ProfileCmd::Git { name, email } => {
            update(paths, ProfileChange::Git { name, email }).await?;
        }
        ProfileCmd::Put { path, file } => {
            let mut body = Vec::new();
            match file {
                Some(f) => body = std::fs::read(f)?,
                None => {
                    std::io::stdin().read_to_end(&mut body)?;
                }
            }
            put(paths, BTreeMap::from([(path, body)])).await?;
        }
        ProfileCmd::Cat { path } => match get(paths).await?.files.get(&path) {
            Some(f) => {
                let body = dine::blobs::download(|req| request(paths, req), &f.sha256).await?;
                std::io::stdout().write_all(&body)?;
            }
            None => anyhow::bail!("the profile has no {path}"),
        },
        ProfileCmd::Rm { path } => {
            update(paths, ProfileChange::RemoveFile { path }).await?;
        }
        ProfileCmd::Learn { on } => {
            let on = on == "on";
            update(paths, ProfileChange::Learn { on }).await?;
            println!("{}", learning(on));
        }
        ProfileCmd::Import {
            dry_run,
            claude_md,
            agents_md,
        } => {
            let home =
                std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME is not set"))?;
            let named: Vec<(&str, &std::path::Path)> = [
                (".claude/CLAUDE.md", claude_md.as_deref()),
                (".codex/AGENTS.md", agents_md.as_deref()),
            ]
            .into_iter()
            .filter_map(|(rel, from)| Some((rel, from?)))
            .collect();
            let (files, skipped) =
                dine::profile_import::collect(std::path::Path::new(&home), &named);
            for f in &skipped {
                eprintln!("skipped {f}");
            }
            if let Some((rel, _)) = named.iter().find(|(rel, _)| !files.contains_key(*rel)) {
                anyhow::bail!("{rel} was named but could not be imported");
            }
            for (path, body) in &files {
                println!("{path}  ({} bytes)", body.len());
            }
            let git = (
                dine::profile_import::git_config("user.name"),
                dine::profile_import::git_config("user.email"),
            );
            if let (Some(n), Some(e)) = &git {
                println!("git: {n} <{e}>");
            }
            if dry_run {
                return Ok(());
            }
            if !files.is_empty() {
                put(paths, files).await?;
            }
            if let (Some(name), Some(email)) = git {
                update(paths, ProfileChange::Git { name, email }).await?;
            }
            println!("imported; every sandbox on every machine gets these");
        }
        ProfileCmd::Plugins { cmd } => plugins(paths, cmd).await?,
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum PluginsCmd {
    /// List the plugins sandboxes get.
    Ls,
    /// Give sandboxes a Claude Code plugin installed on this machine, at
    /// its installed version: NAME or NAME@MARKETPLACE. Adding it again
    /// takes the version installed now.
    Add { name: String },
    /// Take a plugin away from sandboxes.
    Remove { name: String },
}

async fn plugins(paths: &Paths, cmd: PluginsCmd) -> anyhow::Result<()> {
    let p = get(paths).await?;
    let (plugins, files) = match cmd {
        PluginsCmd::Ls => {
            if p.plugins.plugins.is_empty() {
                println!("no plugins; add one with dine profile plugins add NAME");
            }
            plugin_lines(&p);
            return Ok(());
        }
        PluginsCmd::Add { name } => {
            let home =
                std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("HOME is not set"))?;
            let home = std::path::Path::new(&home);
            let id = dine::plugin_import::resolve(home, &name).map_err(anyhow::Error::msg)?;
            let found = dine::plugin_import::collect(home, &[&id]);
            if !found.plugins.plugins.contains_key(&id) {
                anyhow::bail!("{}", found.skipped.join("; "));
            }
            for f in &found.skipped {
                eprintln!("skipped {f}");
            }
            let (plugins, mut files) = dine::plugin_import::with_added(&p, &found);
            files.extend(upload(paths, found.files).await?);
            (plugins, files)
        }
        PluginsCmd::Remove { name } => {
            let id = dine::plugin_import::pick(p.plugins.plugins.keys(), &name).map_err(|e| {
                anyhow::anyhow!(e.unwrap_or_else(|| format!("sandboxes get no plugin {name}")))
            })?;
            dine::plugin_import::removed(&p, &id).expect("picked from the profile's plugins")
        }
    };
    let p = update(paths, ProfileChange::SetPlugins { plugins, files }).await?;
    plugin_lines(&p);
    println!("every sandbox on every machine gets these plugins");
    Ok(())
}

fn show(p: &Profile) {
    match (&p.git_name, &p.git_email) {
        (Some(n), Some(e)) => println!("git: {n} <{e}>"),
        _ => println!("git: each machine's own git identity"),
    }
    println!("{}", learning(p.learn));
    for line in dine::profile_import::summary(p) {
        println!("{line}");
    }
    if p.files.is_empty() {
        println!("no files; add some with dine profile put or dine profile import");
    }
    for (path, f) in &p.files {
        if p.plugins.owner_of(path).is_none() {
            let kind = if f.binary { ", binary" } else { "" };
            println!("{path}  ({} bytes{kind})", f.size);
        }
    }
    plugin_lines(p);
}

/// A line per Claude Code plugin: version, commit, where it came from and
/// its files.
fn plugin_lines(p: &Profile) {
    for (id, plugin) in &p.plugins.plugins {
        let mut about = plugin.version.clone();
        if let Some(c) = &plugin.git_commit {
            about.push_str(&format!(", commit {}", &c[..c.len().min(12)]));
        }
        let market = id.split_once('@').map_or("", |(_, m)| m);
        if let Some(m) = p.plugins.marketplaces.get(market) {
            about.push_str(&format!(", from {}", source(&m.source)));
        }
        let (n, bytes) = p
            .files
            .iter()
            .filter(|(path, _)| p.plugins.owner_of(path) == Some(id.as_str()))
            .fold((0, 0), |(n, b), (_, f)| (n + 1, b + f.size));
        println!("plugin {id}  {about}  ({n} files, {bytes} bytes)");
    }
}

/// A marketplace source in a few words, e.g. `github example/plugins`.
fn source(s: &serde_json::Value) -> String {
    let kind = s["source"].as_str().unwrap_or("unknown");
    match ["repo", "url", "path", "package"]
        .iter()
        .find_map(|k| s[*k].as_str())
    {
        Some(at) => format!("{kind} {at}"),
        None => kind.to_owned(),
    }
}

/// Uploads each file's contents that dined lacks, then adds them all to
/// the profile in one change.
async fn put(paths: &Paths, files: BTreeMap<String, Vec<u8>>) -> anyhow::Result<Profile> {
    let files = upload(paths, files).await?;
    update(paths, ProfileChange::PutBlobs { files }).await
}

/// Uploads each file's contents that dined lacks.
async fn upload(
    paths: &Paths,
    files: BTreeMap<String, Vec<u8>>,
) -> anyhow::Result<BTreeMap<String, FileRef>> {
    let mut refs = BTreeMap::new();
    for (path, body) in files {
        let f = dine::blobs::upload(|req| request(paths, req), &body).await?;
        refs.insert(path, f);
    }
    Ok(refs)
}

/// One request on its own connection.
async fn request(paths: &Paths, req: Request) -> anyhow::Result<Response> {
    Client::connect(&paths.socket).await?.request(&req).await
}

fn learning(on: bool) -> &'static str {
    if on {
        "learning: on, memory agents write reaches every agent"
    } else {
        "learning: off, memory agents write stays in their sandbox"
    }
}

async fn get(paths: &Paths) -> anyhow::Result<Profile> {
    match Client::connect(&paths.socket)
        .await?
        .request(&Request::ProfileGet)
        .await?
    {
        Response::Profile { profile, .. } => Ok(*profile),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

async fn update(paths: &Paths, change: ProfileChange) -> anyhow::Result<Profile> {
    match Client::connect(&paths.socket)
        .await?
        .request(&Request::ProfileUpdate { change })
        .await?
    {
        Response::Profile { profile, .. } => Ok(*profile),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}
