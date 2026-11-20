//! `dine db`: databases agents query through dined's database proxy. The
//! password is read from standard input and stays sealed on the control
//! plane; a sandbox logs in with a placeholder. See docs/databases.md.

use clap::Subcommand;
use dine::paths::Paths;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::PathBuf;

// Parsed once per command: its size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum DbCmd {
    /// Store a database. The password is read from standard input. Give
    /// agents a role that can only read; the proxy's read-only guard, on
    /// unless --read-write, is a second layer.
    Add {
        name: String,
        /// Only postgres for now.
        #[arg(long, default_value = "postgres")]
        engine: String,
        /// Where the proxy connects: an address on the network, or a name.
        #[arg(long)]
        host: String,
        #[arg(long, default_value_t = 5432)]
        port: u16,
        #[arg(long)]
        database: String,
        #[arg(long)]
        user: String,
        /// The machine network it is reached from (dine machine set --network).
        #[arg(long)]
        network: String,
        /// verify-full (default), require, or disable for a private address.
        #[arg(long, default_value = "verify-full")]
        sslmode: String,
        /// The name the server's certificate is for, when it is not --host.
        #[arg(long)]
        tls_name: Option<String>,
        /// A PEM file with the CA to trust, or `rds` for AWS RDS's own
        /// trust store (taken by itself for a *.rds.amazonaws.com host);
        /// default: the public web roots.
        #[arg(long)]
        ca: Option<PathBuf>,
        /// Let agents write. Off by default.
        #[arg(long)]
        read_write: bool,
        /// Seconds a statement may run before the proxy cancels it.
        #[arg(long, value_name = "SECONDS")]
        statement_timeout: Option<u64>,
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
    /// List databases: where each is, its network and its guard.
    Ls,
    /// Replace a database's guard: read-only (the default) or --read-write,
    /// and a statement timeout (none without --statement-timeout).
    Guard {
        name: String,
        #[arg(long)]
        read_write: bool,
        #[arg(long, value_name = "SECONDS")]
        statement_timeout: Option<u64>,
    },
    /// Log in from this machine, which must be on the database's network,
    /// and say what its role may do.
    Test { name: String },
    /// Delete a database. A sandbox it is granted to must give it up first.
    Rm { name: String },
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match dine::device_key::send(paths, req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn databases(paths: &Paths) -> anyhow::Result<Vec<CredentialInfo>> {
    match ask(paths, &Request::CredList).await? {
        Response::Credentials { credentials } => {
            Ok(credentials.into_iter().filter(|c| c.db.is_some()).collect())
        }
        other => anyhow::bail!("unexpected answer: {other:?}"),
    }
}

async fn id_of(paths: &Paths, name: &str) -> anyhow::Result<String> {
    databases(paths)
        .await?
        .into_iter()
        .find(|c| c.name == name || c.id == name)
        .map(|c| c.id)
        .ok_or_else(|| anyhow::anyhow!("no database named {name}; see dine db ls"))
}

/// The guard in words: "read-only, statements stop after 30 s".
pub fn guard_words(d: &dine_proto::db::DbInfo) -> String {
    let mut s = match d.read_only {
        true => "read-only".to_owned(),
        false => "agents may write".to_owned(),
    };
    if let Some(ms) = d.statement_timeout_ms {
        s.push_str(&format!(", statements stop after {} s", ms.div_ceil(1000)));
    }
    s
}

fn seconds(s: Option<u64>) -> anyhow::Result<Option<u64>> {
    match s {
        Some(0) => {
            anyhow::bail!("a statement timeout of 0 s stops everything: leave it out for none")
        }
        s => Ok(s.map(|s| s.saturating_mul(1000))),
    }
}

pub async fn run(paths: &Paths, cmd: DbCmd) -> anyhow::Result<()> {
    match cmd {
        DbCmd::Add {
            name,
            engine,
            host,
            port,
            database,
            user,
            network,
            sslmode,
            tls_name,
            ca,
            read_write,
            statement_timeout,
            tags,
        } => {
            let ca = match ca {
                Some(f) if f.as_os_str() == "rds" => Some("rds".to_owned()),
                Some(f) => Some(
                    std::fs::read_to_string(&f)
                        .map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?,
                ),
                None => None,
            };
            let mut password = String::new();
            std::io::Read::read_to_string(
                &mut std::io::Read::take(std::io::stdin(), 8192),
                &mut password,
            )?;
            let password = password.lines().next().unwrap_or_default().to_owned();
            if password.is_empty() {
                anyhow::bail!(
                    "no password on standard input: dine db add NAME ... < password-file"
                );
            }
            let r = ask(
                paths,
                &Request::DbAdd {
                    name,
                    engine,
                    host,
                    port,
                    database,
                    user,
                    password,
                    network,
                    sslmode,
                    tls_name,
                    ca,
                    read_only: !read_write,
                    statement_timeout_ms: seconds(statement_timeout)?,
                    tags,
                },
            )
            .await?;
            let Response::Credentials { credentials } = r else {
                anyhow::bail!("unexpected answer: {r:?}");
            };
            for c in credentials {
                let d = c.db.unwrap_or_default();
                println!(
                    "stored database {} ({}, network {}, {})",
                    c.name,
                    d.target(),
                    d.network,
                    guard_words(&d)
                );
                if !d.read_only {
                    println!(
                        "agents may write: give them a role that can only read unless the work needs more"
                    );
                }
            }
            Ok(())
        }
        DbCmd::Ls => {
            let ds = databases(paths).await?;
            if ds.is_empty() {
                println!(
                    "No databases. Add one with: dine db add NAME --host HOST --database DB --user USER --network NET < password-file"
                );
            }
            for c in ds {
                let d = c.db.unwrap_or_default();
                let tls = match d.tls_name.as_deref() {
                    Some(n) => format!("{} as {n}", d.sslmode),
                    None => d.sslmode.clone(),
                };
                println!("{}  {}  {}", c.name, d.engine, d.target());
                println!("  network {}; TLS {tls}; {}", d.network, guard_words(&d));
            }
            Ok(())
        }
        DbCmd::Guard {
            name,
            read_write,
            statement_timeout,
        } => {
            let name = id_of(paths, &name).await?;
            ask(
                paths,
                &Request::DbGuard {
                    name,
                    read_only: !read_write,
                    statement_timeout_ms: seconds(statement_timeout)?,
                },
            )
            .await
            .map(drop)
        }
        DbCmd::Test { name } => {
            let name = id_of(paths, &name).await?;
            match ask(paths, &Request::DbTest { name }).await? {
                Response::DbTested { report } => {
                    println!("{}", report.words());
                    Ok(())
                }
                other => anyhow::bail!("unexpected answer: {other:?}"),
            }
        }
        DbCmd::Rm { name } => {
            let name = id_of(paths, &name).await?;
            ask(paths, &Request::CredRemove { name }).await.map(drop)
        }
    }
}
