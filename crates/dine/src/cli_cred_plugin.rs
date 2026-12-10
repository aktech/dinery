//! `dine cred-plugin`: credential plug-ins, programs the owner installs on
//! this machine to log in to a service for sandboxes where swapping a
//! header does not work (Redis AUTH, say). Secrets are read from standard
//! input and stay sealed on the control plane; a sandbox gets a
//! placeholder. See docs/credential-plugins.md.

use clap::Subcommand;
use dine::paths::Paths;
use dine_proto::cred_plugin::PluginInfo;
use dine_proto::{Request, Response};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum CredPluginCmd {
    /// Install a plug-in from its folder (which holds dine-plugin.json):
    /// its files are copied into dine's data and pinned. The owner at the
    /// machine only.
    Install {
        dir: PathBuf,
        /// Install it under another name (to run it twice, on two ports).
        #[arg(long)]
        name: Option<String>,
        /// The port it serves on inside sandboxes, instead of the manifest's.
        #[arg(long)]
        port: Option<u16>,
        /// Where it may connect, as host:port (repeat it); replaces the
        /// manifest's list.
        #[arg(long = "upstream", value_name = "HOST:PORT")]
        upstreams: Vec<String>,
        /// A program to install as the manifest's exec (a binary built
        /// elsewhere).
        #[arg(long)]
        exec: Option<PathBuf>,
    },
    /// List the plug-ins installed on this machine.
    Ls,
    /// Remove a plug-in: its processes and their sessions end at once.
    Rm { name: String },
    /// Store a credential a plug-in serves. Plain fields as --field
    /// name=value; secret fields on standard input: the value alone when
    /// the plug-in has one secret field, else one name=value per line.
    Add {
        name: String,
        #[arg(long)]
        plugin: String,
        #[arg(long = "field", value_name = "NAME=VALUE")]
        fields: Vec<String>,
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match dine::device_key::send(paths, req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn plugins(paths: &Paths) -> anyhow::Result<Vec<PluginInfo>> {
    match ask(paths, &Request::CredPluginList).await? {
        Response::CredPlugins { plugins } => Ok(plugins),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    }
}

fn absolute(p: PathBuf) -> anyhow::Result<String> {
    let p = std::fs::canonicalize(&p).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))?;
    Ok(p.display().to_string())
}

/// Secret fields from standard input: the whole input for a plug-in with
/// one secret field, else `name=value` lines.
pub fn read_secrets(
    input: &str,
    secret_fields: &[String],
) -> anyhow::Result<BTreeMap<String, String>> {
    let input = input.trim_end_matches(['\n', '\r']);
    match secret_fields {
        [one] if !input.contains('\n') => Ok(BTreeMap::from([(one.clone(), input.to_owned())])),
        _ => {
            let mut out = BTreeMap::new();
            for line in input.lines().filter(|l| !l.trim().is_empty()) {
                let (k, v) = line
                    .split_once('=')
                    .ok_or_else(|| anyhow::anyhow!("each secret line is name=value"))?;
                out.insert(k.trim().to_owned(), v.to_owned());
            }
            Ok(out)
        }
    }
}

fn describe(p: &PluginInfo) -> String {
    match (&p.manifest, &p.problem) {
        (_, Some(problem)) => format!("{}  cannot run: {problem}", p.name),
        (Some(m), None) => format!(
            "{}  {} on port {}  upstreams {}{}  sha256 {}",
            m.name,
            m.protocol,
            m.port,
            m.upstreams.join(", "),
            m.env
                .as_deref()
                .map(|e| format!("  sandboxes get ${e}"))
                .unwrap_or_default(),
            &p.digest[..p.digest.len().min(12)],
        ),
        (None, None) => p.name.clone(),
    }
}

pub async fn run(paths: &Paths, cmd: CredPluginCmd) -> anyhow::Result<()> {
    match cmd {
        CredPluginCmd::Install {
            dir,
            name,
            port,
            upstreams,
            exec,
        } => {
            let req = Request::CredPluginInstall {
                dir: absolute(dir)?,
                name,
                port,
                upstreams: (!upstreams.is_empty()).then_some(upstreams),
                exec: exec.map(absolute).transpose()?,
            };
            match ask(paths, &req).await? {
                Response::CredPlugins { plugins } => {
                    for p in &plugins {
                        println!("installed {}", describe(p));
                    }
                }
                other => anyhow::bail!("unexpected answer: {other:?}"),
            }
        }
        CredPluginCmd::Ls => {
            let all = plugins(paths).await?;
            if all.is_empty() {
                println!("no credential plug-in is installed on this machine");
            }
            for p in &all {
                println!("{}", describe(p));
            }
        }
        CredPluginCmd::Rm { name } => {
            ask(paths, &Request::CredPluginRemove { name: name.clone() }).await?;
            println!("removed {name}");
        }
        CredPluginCmd::Add {
            name,
            plugin,
            fields,
            tags,
        } => {
            let manifest = plugins(paths)
                .await?
                .into_iter()
                .find(|p| p.name == plugin)
                .and_then(|p| p.manifest)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "plug-in {plugin} is not installed on this machine (dine cred-plugin ls)"
                    )
                })?;
            let fields: BTreeMap<String, String> = fields
                .iter()
                .map(|f| {
                    f.split_once('=')
                        .map(|(k, v)| (k.to_owned(), v.to_owned()))
                        .ok_or_else(|| anyhow::anyhow!("--field takes name=value, not {f}"))
                })
                .collect::<anyhow::Result<_>>()?;
            let secret_fields: Vec<String> = manifest
                .fields
                .iter()
                .filter(|f| f.secret)
                .map(|f| f.name.clone())
                .collect();
            let mut input = String::new();
            std::io::Read::read_to_string(
                &mut std::io::Read::take(std::io::stdin(), 256 * 1024),
                &mut input,
            )?;
            let secrets = read_secrets(&input, &secret_fields)?;
            let req = Request::CredPluginAdd {
                name: name.clone(),
                plugin,
                fields,
                secrets: dine_proto::cred_plugin::Secrets(secrets),
                tags,
            };
            match ask(paths, &req).await? {
                Response::Credentials { .. } => println!(
                    "stored {name}; grant it with dine new --cred {name} or dine cred grant"
                ),
                other => anyhow::bail!("unexpected answer: {other:?}"),
            }
        }
    }
    Ok(())
}
