//! `dine ssh-key`: SSH keys agents log in with. dined makes each login
//! itself, so the private key never enters a sandbox.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine::ssh_key::{KeyError, PrivateKey};
use dine_proto::{CredentialInfo, Request, Response};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum SshKeyCmd {
    /// Store an existing private key (an OpenSSH file, Ed25519). Asks for
    /// its passphrase once if it has one; the passphrase is not kept.
    Add {
        name: String,
        /// The private key file; without it, read from stdin.
        #[arg(long)]
        file: Option<PathBuf>,
        /// What people call it. Default: the key's comment.
        #[arg(long, default_value = "")]
        label: String,
        /// Where it may be used: [user@]host[:port], the host a name, an
        /// address or a range (10.0.0.0/24). Repeat for more.
        #[arg(long = "host")]
        hosts: Vec<String>,
    },
    /// Make a new Ed25519 key and print its public key, to copy into
    /// authorized_keys on its hosts.
    Gen {
        name: String,
        #[arg(long, default_value = "")]
        label: String,
        #[arg(long = "host")]
        hosts: Vec<String>,
    },
    /// List SSH keys: label, fingerprint, hosts and pinned host keys.
    Ls,
    /// Delete an SSH key. A sandbox it is granted to must give it up first.
    Rm { name: String },
    /// Print a key's hosts, or replace them with HOSTS.
    Hosts { name: String, hosts: Vec<String> },
    /// Pin a host's key for NAME: the --key given (a known_hosts line's
    /// `type base64`), else what the host answers from this machine. A
    /// host's first login pins it the same way. HOST is host[:port].
    Pin {
        name: String,
        host: String,
        #[arg(long = "key")]
        keys: Vec<String>,
    },
    /// Forget a host's pinned keys, after its key changed on purpose.
    Unpin { name: String, host: String },
    /// The latest signatures dine made or refused for sandboxes' logins.
    Log { name: Option<String> },
}

/// `host[:port]`, checked as one host.
fn host_port(s: &str) -> anyhow::Result<(String, u16)> {
    let h: dine_proto::ssh::SshHost = s.parse().map_err(anyhow::Error::msg)?;
    let host = h
        .concrete()
        .filter(|_| h.user.is_none())
        .ok_or_else(|| anyhow::anyhow!("{s:?} is not one host: give host[:port]"))?;
    Ok((host, h.port))
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn keys(paths: &Paths) -> anyhow::Result<Vec<CredentialInfo>> {
    match ask(paths, &Request::CredList).await? {
        Response::Credentials { credentials } => Ok(credentials
            .into_iter()
            .filter(|c| c.ssh.is_some())
            .collect()),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    }
}

/// The id requests take for the key people call `name`.
async fn id_of(paths: &Paths, name: &str) -> anyhow::Result<String> {
    keys(paths)
        .await?
        .into_iter()
        .find(|c| c.name == name || c.id == name)
        .map(|c| c.id)
        .ok_or_else(|| anyhow::anyhow!("no SSH key named {name}; see dine ssh-key ls"))
}

fn print_added(r: Response) -> anyhow::Result<()> {
    let Response::SshKey { key } = r else {
        anyhow::bail!("unexpected answer: {r:?}");
    };
    let s = key.ssh.unwrap_or_default();
    println!(
        "stored SSH key {} (fingerprint {})",
        key.name,
        dine_proto::masked(&s.fingerprint)
    );
    println!("Its public key, for ~/.ssh/authorized_keys on its hosts:");
    println!("{}", s.public);
    Ok(())
}

pub async fn run(paths: &Paths, cmd: SshKeyCmd) -> anyhow::Result<()> {
    match cmd {
        SshKeyCmd::Add {
            name,
            file,
            label,
            hosts,
        } => {
            let text = match &file {
                Some(f) => std::fs::read_to_string(f)?,
                // A terminal gives one line; a key file has several.
                None if std::io::IsTerminal::is_terminal(&std::io::stdin()) => {
                    anyhow::bail!("give the private key with --file PATH")
                }
                None => crate::cli_policy::read_secret("Private key: ")?,
            };
            // Asked once, only when the file has one; checked here first so
            // a wrong one is asked about before anything is sent.
            let passphrase = match PrivateKey::from_openssh(&text, None) {
                Ok(_) => None,
                Err(KeyError::NeedsPassphrase) => {
                    let p = crate::cli_policy::read_secret("Passphrase: ")?;
                    PrivateKey::from_openssh(&text, Some(&p))?;
                    Some(p)
                }
                Err(e) => return Err(e.into()),
            };
            let r = ask(
                paths,
                &Request::SshKeyAdd {
                    name,
                    label,
                    private_key: Some(text),
                    passphrase,
                    hosts,
                },
            )
            .await?;
            print_added(r)
        }
        SshKeyCmd::Gen { name, label, hosts } => print_added(
            ask(
                paths,
                &Request::SshKeyAdd {
                    name,
                    label,
                    private_key: None,
                    passphrase: None,
                    hosts,
                },
            )
            .await?,
        ),
        SshKeyCmd::Ls => {
            let keys = keys(paths).await?;
            if keys.is_empty() {
                println!("No SSH keys. Make one with: dine ssh-key gen NAME --host HOST");
            }
            for k in keys {
                let s = k.ssh.clone().unwrap_or_default();
                println!(
                    "{}  {}  fingerprint {}",
                    dine::identity::tagged(&k),
                    k.name,
                    dine_proto::masked(&s.fingerprint)
                );
                let hosts = match s.hosts.is_empty() {
                    true => "none: it signs nothing until one is added".to_owned(),
                    false => s.hosts.join(", "),
                };
                println!("  hosts: {hosts}");
                for h in &s.known_hosts {
                    let at = match h.port {
                        22 => h.host.clone(),
                        p => format!("[{}]:{p}", h.host),
                    };
                    println!("  pinned: {at} {}", h.key);
                }
            }
            Ok(())
        }
        SshKeyCmd::Rm { name } => {
            let name = id_of(paths, &name).await?;
            ask(paths, &Request::CredRemove { name }).await.map(drop)
        }
        SshKeyCmd::Pin { name, host, keys } => {
            let id = id_of(paths, &name).await?;
            let (host, port) = host_port(&host)?;
            let (keys, from) = match keys.is_empty() {
                false => (keys, None),
                true => {
                    let found = dine::ssh_broker::scan(&host, port)
                        .await
                        .map_err(anyhow::Error::msg)?;
                    let here = std::fs::read_to_string("/proc/sys/kernel/hostname")
                        .map(|h| h.trim().to_owned())
                        .ok();
                    (found, here)
                }
            };
            for k in &keys {
                println!("pinning {host}:{port} {k}");
            }
            ask(
                paths,
                &Request::SshKeyPin {
                    name: id,
                    host,
                    port,
                    keys,
                    from,
                },
            )
            .await
            .map(drop)
        }
        SshKeyCmd::Unpin { name, host } => {
            let id = id_of(paths, &name).await?;
            let (host, port) = host_port(&host)?;
            ask(
                paths,
                &Request::SshKeyUnpin {
                    name: id,
                    host,
                    port,
                },
            )
            .await
            .map(drop)
        }
        SshKeyCmd::Log { name } => {
            let key = match name {
                Some(n) => Some(id_of(paths, &n).await?),
                None => None,
            };
            let Response::SshUses { uses } = ask(paths, &Request::SshUseList { key }).await? else {
                anyhow::bail!("unexpected answer");
            };
            if uses.is_empty() {
                println!("No signatures yet.");
            }
            for u in uses {
                let at = jiff::Timestamp::from_millisecond(u.at_ms as i64)
                    .map(|t| t.strftime("%Y-%m-%d %H:%M:%S").to_string())
                    .unwrap_or_default();
                let dest = format!(
                    "{}@{}:{}",
                    u.user.as_deref().unwrap_or("?"),
                    u.host.as_deref().unwrap_or("?"),
                    u.port.map_or("?".into(), |p| p.to_string())
                );
                let outcome = match &u.refused {
                    None => "signed".to_owned(),
                    Some(why) => format!("refused: {why}"),
                };
                println!(
                    "{at}  {}  {dest}  {}  {}  {outcome}",
                    u.key, u.workspace, u.machine
                );
            }
            Ok(())
        }
        SshKeyCmd::Hosts { name, hosts } => {
            let id = id_of(paths, &name).await?;
            if hosts.is_empty() {
                let k = keys(paths).await?.into_iter().find(|k| k.id == id);
                for h in k.and_then(|k| k.ssh).map(|s| s.hosts).unwrap_or_default() {
                    println!("{h}");
                }
                return Ok(());
            }
            ask(paths, &Request::SshKeyHosts { name: id, hosts })
                .await
                .map(drop)
        }
    }
}
