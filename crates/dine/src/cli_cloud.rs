//! `dine cloud`: AWS, GCP and Azure accounts agents use through dined. The
//! secret is read from stdin or a key file, never an argument, and stays on
//! the control plane.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::cloud::CloudSpec;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum CloudCmd {
    /// Store a cloud account. Prefer least privilege: a role or service
    /// account that can do only what the agents' work needs.
    Add {
        #[command(subcommand)]
        provider: Provider,
    },
    /// List cloud accounts and what they allow.
    Ls,
    /// Delete a cloud account. A sandbox it is granted to must give it up first.
    Rm { name: String },
}

#[derive(Subcommand)]
pub enum Provider {
    /// An IAM access key, its secret read from stdin. With --role-arn, dined
    /// assumes that role and signs with its short-lived credentials.
    Aws {
        #[arg(long)]
        access_key_id: String,
        #[arg(long)]
        role_arn: Option<String>,
        #[arg(long)]
        external_id: Option<String>,
        /// A session policy narrowing the role: a JSON file.
        #[arg(long)]
        session_policy: Option<PathBuf>,
        /// The only services agents may call (s3, ec2, ...). Repeat for more; none: any.
        #[arg(long = "service")]
        services: Vec<String>,
        /// The only regions. Repeat for more; none: any.
        #[arg(long = "region")]
        regions: Vec<String>,
        /// The only actions, service:Action with * for any run of letters
        /// (s3:Get*, sqs:SendMessage). Repeat for more; none: any.
        #[arg(long = "action")]
        actions: Vec<String>,
        #[arg(long)]
        name: Option<String>,
    },
    /// A service account's JSON key file.
    Gcp {
        #[arg(long)]
        key_file: PathBuf,
        /// OAuth scopes of the tokens dined mints. Default: cloud-platform.
        #[arg(long = "scope")]
        scopes: Vec<String>,
        #[arg(long)]
        name: Option<String>,
    },
    /// A service principal, its client secret read from stdin.
    Azure {
        #[arg(long)]
        tenant_id: String,
        #[arg(long)]
        client_id: String,
        #[arg(long)]
        subscription_id: Option<String>,
        /// The resources agents may get tokens for (https://management.azure.com/, ...).
        #[arg(long = "resource")]
        resources: Vec<String>,
        #[arg(long)]
        name: Option<String>,
    },
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn accounts(paths: &Paths) -> anyhow::Result<Vec<CredentialInfo>> {
    match ask(paths, &Request::CredList).await? {
        Response::Credentials { credentials } => Ok(credentials
            .into_iter()
            .filter(|c| c.cloud.is_some())
            .collect()),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    }
}

/// What an account allows, in one line.
fn allows(spec: &CloudSpec) -> String {
    let any = |l: &[String], what: &str| match l.is_empty() {
        true => format!("any {what}"),
        false => l.join(", "),
    };
    match spec {
        CloudSpec::Aws {
            role_arn,
            services,
            regions,
            actions,
            ..
        } => format!(
            "{}; services {}; regions {}; actions {}",
            role_arn
                .as_deref()
                .map_or("the access key itself".to_owned(), |r| format!(
                    "assumes {r}"
                )),
            any(services, "service"),
            any(regions, "region"),
            any(actions, "action")
        ),
        CloudSpec::Gcp {
            client_email,
            federation: Some(f),
            ..
        } => format!(
            "{client_email}; no key (workload identity pool {}); roles {}",
            f.pool,
            any(&f.roles, "role it held before")
        ),
        CloudSpec::Gcp {
            client_email,
            scopes,
            ..
        } => format!(
            "{client_email}; scopes {}",
            any(scopes, "of cloud-platform")
        ),
        CloudSpec::Azure {
            client_id,
            resources,
            ..
        } => format!(
            "service principal {}; resources {}",
            dine_proto::masked(client_id),
            any(resources, "of Azure Resource Manager")
        ),
    }
}

pub async fn run(paths: &Paths, cmd: CloudCmd) -> anyhow::Result<()> {
    match cmd {
        CloudCmd::Add { provider } => {
            let (name, spec, secret) = match provider {
                Provider::Aws {
                    access_key_id,
                    role_arn,
                    external_id,
                    session_policy,
                    services,
                    regions,
                    actions,
                    name,
                } => {
                    let session_policy = session_policy.map(std::fs::read_to_string).transpose()?;
                    let secret = crate::cli_policy::read_secret("AWS secret access key: ")?;
                    let spec = CloudSpec::Aws {
                        access_key_id,
                        role_arn,
                        external_id,
                        session_policy,
                        services,
                        regions,
                        actions,
                        roles_anywhere: None,
                    };
                    (name, spec, secret)
                }
                Provider::Gcp {
                    key_file,
                    scopes,
                    name,
                } => {
                    let text = std::fs::read_to_string(&key_file)
                        .map_err(|e| anyhow::anyhow!("{}: {e}", key_file.display()))?;
                    let key: serde_json::Value = serde_json::from_str(&text)
                        .map_err(|_| anyhow::anyhow!("{} is not JSON", key_file.display()))?;
                    if key["type"] != "service_account" {
                        anyhow::bail!(
                            "{} is not a service account key: dine takes a service account's JSON key, not a user's sign-in",
                            key_file.display()
                        );
                    }
                    let field = |f: &str| key[f].as_str().unwrap_or_default().to_owned();
                    let spec = CloudSpec::Gcp {
                        project_id: field("project_id"),
                        client_email: field("client_email"),
                        scopes,
                        federation: None,
                    };
                    (name, spec, text)
                }
                Provider::Azure {
                    tenant_id,
                    client_id,
                    subscription_id,
                    resources,
                    name,
                } => {
                    let secret = crate::cli_policy::read_secret("Client secret: ")?;
                    let spec = CloudSpec::Azure {
                        tenant_id,
                        client_id,
                        subscription_id,
                        resources,
                        connect: None,
                    };
                    (name, spec, secret)
                }
            };
            if let Some(why) = spec.problem() {
                anyhow::bail!(why);
            }
            let r = ask(paths, &Request::CloudAdd { name, spec, secret }).await?;
            let Response::Credentials { credentials } = r else {
                anyhow::bail!("unexpected answer: {r:?}");
            };
            for c in credentials {
                if let Some(s) = &c.cloud {
                    println!("stored {} ({})", c.name, allows(s));
                }
            }
            Ok(())
        }
        CloudCmd::Ls => {
            let list = accounts(paths).await?;
            if list.is_empty() {
                println!("No cloud accounts. Add one with: dine cloud add aws|gcp|azure");
            }
            for c in list {
                let Some(s) = &c.cloud else { continue };
                let account = s.account().map(|a| format!(" {a}")).unwrap_or_default();
                println!("{}  {}{account}", dine::identity::tagged(&c), s.provider());
                println!("  {}", allows(s));
            }
            Ok(())
        }
        CloudCmd::Rm { name } => {
            let c = accounts(paths)
                .await?
                .into_iter()
                .find(|c| c.name == name || c.id == name)
                .ok_or_else(|| {
                    anyhow::anyhow!("no cloud account named {name}; see dine cloud ls")
                })?;
            ask(paths, &Request::CredRemove { name: c.id.clone() }).await?;
            // dine's signing key is gone with it: the pool trusts nothing dine holds.
            if let Some(CloudSpec::Gcp {
                project_id,
                client_email,
                federation: Some(f),
                ..
            }) = &c.cloud
            {
                println!(
                    "Removed {}. dine's signing key is deleted, so dine can no longer reach {project_id}.",
                    c.id
                );
                println!("What dine made stays in the project until you remove it:");
                for cmd in dine::gcp_setup::cleanup_commands(project_id, f, client_email) {
                    println!("  {cmd}");
                }
            }
            Ok(())
        }
    }
}
