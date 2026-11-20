//! `dine kube`: Kubernetes clusters agents use through dined's proxy. The
//! token or client key stays on the control plane.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum KubeCmd {
    /// Store one context of a kubeconfig. Files it names (a CA, a client
    /// certificate and key, a token file) are read here and sent inline.
    Add {
        /// Default: $KUBECONFIG, else ~/.kube/config.
        #[arg(long)]
        kubeconfig: Option<PathBuf>,
        /// Default: the kubeconfig's current context.
        #[arg(long)]
        context: Option<String>,
        /// Default: kube-<context>.
        #[arg(long)]
        name: Option<String>,
        /// The only namespace agents may use. Repeat for more; none: every one.
        #[arg(long = "namespace")]
        namespaces: Vec<String>,
        /// Agents may only get, list and watch.
        #[arg(long)]
        read_only: bool,
        /// For an EKS, GKE or AKS cluster: the cloud account dine makes its
        /// token from (dine cloud ls). Default: the only one of that cloud.
        #[arg(long)]
        cloud: Option<String>,
    },
    /// List clusters: server, context, how dined logs in, and limits.
    Ls,
    /// Replace a cluster's limits: the namespaces given (none: every one),
    /// read-only or not.
    Limits {
        name: String,
        #[arg(long = "namespace")]
        namespaces: Vec<String>,
        #[arg(long)]
        read_only: bool,
    },
    /// Delete a cluster. A sandbox it is granted to must give it up first.
    Rm { name: String },
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn clusters(paths: &Paths) -> anyhow::Result<Vec<CredentialInfo>> {
    match ask(paths, &Request::CredList).await? {
        Response::Credentials { credentials } => Ok(credentials
            .into_iter()
            .filter(|c| c.kube.is_some())
            .collect()),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    }
}

async fn id_of(paths: &Paths, name: &str) -> anyhow::Result<String> {
    clusters(paths)
        .await?
        .into_iter()
        .find(|c| c.name == name || c.id == name)
        .map(|c| c.id)
        .ok_or_else(|| anyhow::anyhow!("no cluster named {name}; see dine kube ls"))
}

fn limits(k: &dine_proto::kube::KubeInfo) -> String {
    let ns = match k.namespaces.is_empty() {
        true => "every namespace".to_owned(),
        false => format!("namespaces {}", k.namespaces.join(", ")),
    };
    match k.read_only {
        true => format!("{ns}, read-only"),
        false => ns,
    }
}

pub async fn run(paths: &Paths, cmd: KubeCmd) -> anyhow::Result<()> {
    match cmd {
        KubeCmd::Add {
            kubeconfig,
            context,
            name,
            namespaces,
            read_only,
            cloud,
        } => {
            let file = match kubeconfig {
                Some(f) => f,
                None => match std::env::var_os("KUBECONFIG").filter(|v| !v.is_empty()) {
                    // Only the first of a list, as kubectl writes to it.
                    Some(v) => std::env::split_paths(&v)
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("KUBECONFIG is empty"))?,
                    None => std::env::var_os("HOME")
                        .map(|h| PathBuf::from(h).join(".kube/config"))
                        .ok_or_else(|| anyhow::anyhow!("name the kubeconfig with --kubeconfig"))?,
                },
            };
            let text = std::fs::read_to_string(&file)
                .map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))?;
            let base = file.parent().unwrap_or(std::path::Path::new("."));
            let k = dine::kubeconfig::parse(&text, context.as_deref(), Some(base))
                .map_err(anyhow::Error::msg)?;
            let r = ask(
                paths,
                &Request::KubeAdd {
                    name,
                    kubeconfig: k.to_kubeconfig(),
                    context: Some(k.name.clone()),
                    namespaces,
                    read_only,
                    cloud,
                },
            )
            .await?;
            let Response::Credentials { credentials } = r else {
                anyhow::bail!("unexpected answer: {r:?}");
            };
            for c in credentials {
                let k = c.kube.unwrap_or_default();
                println!("stored cluster {} ({}, {})", c.name, k.server, limits(&k));
            }
            Ok(())
        }
        KubeCmd::Ls => {
            let cs = clusters(paths).await?;
            if cs.is_empty() {
                println!("No clusters. Add one with: dine kube add --context NAME");
            }
            for c in cs {
                let k = c.kube.unwrap_or_default();
                println!("{}  {}  context {}", c.name, k.server, k.context);
                println!("  logs in with a {}; {}", k.auth, limits(&k));
            }
            Ok(())
        }
        KubeCmd::Limits {
            name,
            namespaces,
            read_only,
        } => {
            let name = id_of(paths, &name).await?;
            ask(
                paths,
                &Request::KubeLimits {
                    name,
                    namespaces,
                    read_only,
                },
            )
            .await
            .map(drop)
        }
        KubeCmd::Rm { name } => {
            let name = id_of(paths, &name).await?;
            ask(paths, &Request::CredRemove { name }).await.map(drop)
        }
    }
}
