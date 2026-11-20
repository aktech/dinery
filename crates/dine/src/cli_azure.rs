//! `dine connect azure`: an Azure account in one Microsoft sign-in, with
//! no client secret; and `dine connect azure-app`, the fleet's Entra app
//! that sign-ins go through, set once.

use clap::{Args, Subcommand};
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::cloud::{AzureAppInfo, AzureSubscription};
use dine_proto::{Request, Response};
use std::io::{BufRead, IsTerminal, Write};

#[derive(Subcommand)]
pub enum AppCmd {
    /// Set the fleet's multi-tenant Entra app (scripts/azure-app.sh runs
    /// this). A new app gets dine's certificate, saved here for adding to
    /// the app; its key never leaves the control plane.
    Add {
        /// The app's Application (client) ID.
        client_id: String,
        /// Your name for it, e.g. Fleet.
        #[arg(long)]
        label: Option<String>,
        /// The dine app's address ending in /connectors/callback, as
        /// registered with the app.
        #[arg(long)]
        redirect_uri: String,
        /// Where to save dine's certificate (public), PEM.
        #[arg(long, default_value = "dine-azure.pem")]
        cert_out: std::path::PathBuf,
    },
    /// The fleet's Entra apps and the accounts connected through each.
    Ls,
    /// Remove an app no account uses.
    Rm { id: String },
}

#[derive(Args)]
pub struct ConnectArgs {
    /// The directory to sign in to (its id or a domain). Default: your
    /// work or school account's own.
    #[arg(long)]
    tenant: Option<String>,
    /// The Entra app to go through, by id (dine connect azure-app ls).
    /// Default: the first.
    #[arg(long)]
    app: Option<String>,
    /// The subscription, by id. Asked when the sign-in sees several.
    #[arg(long)]
    subscription: Option<String>,
    /// One resource group of it: the least access. None: the whole
    /// subscription (asked at a terminal).
    #[arg(long)]
    resource_group: Option<String>,
    /// What agents may do: reader, contributor, storage-read,
    /// storage-write, or any role's name or id. Asked when not given.
    #[arg(long)]
    role: Option<String>,
    /// The resources agents get tokens for (arm, storage, keyvault, graph,
    /// loganalytics); repeat for several. Default: what the role needs.
    #[arg(long = "resource")]
    resources: Vec<String>,
    /// Your name for the account, e.g. Work.
    #[arg(long)]
    label: Option<String>,
    /// A tag for it; repeat for several.
    #[arg(long = "tag")]
    tags: Vec<String>,
    /// Give the role without asking to confirm it.
    #[arg(long)]
    yes: bool,
    /// Disconnect this account instead: sign in to delete the role dine
    /// gave it, then remove it.
    #[arg(long, conflicts_with_all = ["subscription", "resource_group", "role", "resources", "label", "tags", "tenant", "app"])]
    remove: Option<String>,
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

async fn apps(paths: &Paths) -> anyhow::Result<Vec<AzureAppInfo>> {
    match ask(paths, &Request::AzureAppList).await? {
        Response::AzureApps { apps } => Ok(apps),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

pub async fn app(paths: &Paths, cmd: AppCmd) -> anyhow::Result<()> {
    match cmd {
        AppCmd::Add {
            client_id,
            label,
            redirect_uri,
            cert_out,
        } => {
            let r = ask(
                paths,
                &Request::AzureAppSet {
                    client_id: client_id.clone(),
                    label,
                    redirect_uri,
                },
            )
            .await?;
            let Response::AzureApps { apps } = r else {
                anyhow::bail!("unexpected reply {r:?}");
            };
            let a = apps
                .iter()
                .find(|a| a.client_id.eq_ignore_ascii_case(client_id.trim()))
                .ok_or_else(|| anyhow::anyhow!("the machine kept no app"))?;
            std::fs::write(&cert_out, &a.cert_pem)
                .map_err(|e| anyhow::anyhow!("{}: {e}", cert_out.display()))?;
            println!(
                "Set Entra app {} ({}), id {}. dine's certificate (public) is in {}, thumbprint {}.",
                a.label,
                a.client_id,
                a.id,
                cert_out.display(),
                a.thumbprint
            );
            println!("If the app does not have it yet, add it:");
            println!(
                "  az ad app credential reset --id {} --cert @{} --append",
                a.client_id,
                cert_out.display()
            );
        }
        AppCmd::Ls => {
            let list = apps(paths).await?;
            if list.is_empty() {
                println!(
                    "No Entra app: make one with scripts/azure-app.sh https://YOUR-DINE/connectors/callback"
                );
            }
            for a in list {
                let accounts = match a.accounts.is_empty() {
                    true => "-".to_owned(),
                    false => a.accounts.join(", "),
                };
                println!(
                    "{}  {}  {}  certificate {}  {}  {accounts}",
                    a.id, a.label, a.client_id, a.thumbprint, a.redirect_uri
                );
            }
        }
        AppCmd::Rm { id } => {
            ask(paths, &Request::AzureAppRemove { id: id.clone() }).await?;
            println!("Removed Entra app {id}; delete it in Entra too if no other fleet uses it");
        }
    }
    Ok(())
}

/// A line from the person at the terminal, or none when there is no terminal.
fn prompt(q: &str) -> anyhow::Result<Option<String>> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }
    print!("{q}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(Some(line.trim().to_owned()))
}

/// Picks one of `items` by number, or none.
fn pick<'a, T>(what: &str, items: &'a [T], show: impl Fn(&T) -> String) -> anyhow::Result<&'a T> {
    for (i, x) in items.iter().enumerate() {
        println!("  {}. {}", i + 1, show(x));
    }
    let n = prompt(&format!("{what} (1-{}): ", items.len()))?.ok_or_else(|| {
        anyhow::anyhow!("name the {what} with its flag; there is no terminal to ask at")
    })?;
    n.parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| items.get(i))
        .ok_or_else(|| anyhow::anyhow!("{n:?} is not one of the numbers"))
}

pub async fn connect(paths: &Paths, a: ConnectArgs) -> anyhow::Result<()> {
    let r = ask(
        paths,
        &Request::AzureConnectBegin {
            app: a.app.clone(),
            tenant: a.tenant.clone(),
            redirect_uri: None,
            remove: a.remove.clone(),
        },
    )
    .await?;
    let Response::AzureConnectStart { id, url } = r else {
        anyhow::bail!("unexpected reply {r:?}");
    };
    println!("Open this in a browser where you use the dine app, and sign in to Microsoft:");
    println!("\n  {url}\n");
    println!("Waiting for the sign-in (15 minutes at most)...");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(16 * 60);
    let state = loop {
        let r = ask(paths, &Request::AzureConnectStatus { id: id.clone() }).await?;
        match &r {
            Response::AzureConnectState { state, .. } if state == "signin" => {}
            Response::AzureConnectState { .. } => break r,
            other => anyhow::bail!("unexpected reply {other:?}"),
        }
        if std::time::Instant::now() >= deadline {
            anyhow::bail!("the sign-in did not finish in time: start again");
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    };
    let Response::AzureConnectState {
        state,
        message,
        tenant,
        account,
        subscriptions,
        roles,
        credential,
        ..
    } = state
    else {
        unreachable!()
    };
    match state.as_str() {
        "removed" => {
            println!("{}", message.unwrap_or_default());
            return Ok(());
        }
        "failed" => anyhow::bail!(message.unwrap_or_else(|| "Azure did not connect".into())),
        // Chosen in the browser meanwhile.
        "connected" => {
            println!(
                "Connected {}",
                credential.map(|c| c.name).unwrap_or_default()
            );
            return Ok(());
        }
        _ => {}
    }
    println!(
        "Signed in{} to directory {}.",
        account.map(|a| format!(" as {a}")).unwrap_or_default(),
        tenant.unwrap_or_default()
    );
    let sub: &AzureSubscription = match &a.subscription {
        Some(s) => subscriptions
            .iter()
            .find(|x| x.id.eq_ignore_ascii_case(s))
            .ok_or_else(|| anyhow::anyhow!("the sign-in sees no enabled subscription {s}"))?,
        None if subscriptions.len() == 1 => &subscriptions[0],
        None => pick("Subscription", &subscriptions, |s| {
            format!("{} ({})", s.name, s.id)
        })?,
    };
    let group = match &a.resource_group {
        Some(g) => Some(
            sub.groups
                .iter()
                .find(|x| x.eq_ignore_ascii_case(g))
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("{} has no resource group {g}", sub.name))?,
        ),
        None if a.yes || sub.groups.is_empty() => None,
        None => {
            println!("Where in {}: 0. the whole subscription", sub.name);
            for (i, g) in sub.groups.iter().enumerate() {
                println!("  {}. resource group {g}", i + 1);
            }
            let n = prompt(&format!(
                "Where (0-{}; one group is the least access): ",
                sub.groups.len()
            ))?
            .unwrap_or_else(|| "0".into());
            match n.parse::<usize>().ok() {
                Some(0) => None,
                Some(i) => Some(
                    sub.groups
                        .get(i - 1)
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!("{n:?} is not one of the numbers"))?,
                ),
                None => anyhow::bail!("{n:?} is not one of the numbers"),
            }
        }
    };
    let role = match &a.role {
        Some(r) => r.clone(),
        None => {
            println!("What may agents do? Or type a role's name or id.");
            for (i, r) in roles.iter().enumerate() {
                println!("  {}. {}: {}", i + 1, r.name, r.detail);
            }
            let n =
                prompt(&format!("Role (1-{}, or a name): ", roles.len()))?.ok_or_else(|| {
                    anyhow::anyhow!("name the role with --role; there is no terminal to ask at")
                })?;
            match n
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| roles.get(i))
            {
                Some(r) => r.key.clone(),
                None => n,
            }
        }
    };
    let scope = match &group {
        Some(g) => format!("/subscriptions/{}/resourceGroups/{g}", sub.id),
        None => format!("/subscriptions/{}", sub.id),
    };
    let app = apps(paths)
        .await?
        .into_iter()
        .find(|x| a.app.as_ref().is_none_or(|id| &x.id == id));
    let role_name = roles
        .iter()
        .find(|r| r.key == role)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| role.clone());
    let where_ = match &group {
        Some(g) => format!("resource group {g} in {}", sub.name),
        None => format!("the whole subscription {}", sub.name),
    };
    println!(
        "\ndine gives its app {} (application {}) the role {role_name} on {where_} ({scope}), signed in as you. Agents you grant the account get hour-long tokens that act with that role only; sandboxes see placeholders.",
        app.as_ref().map(|x| x.label.as_str()).unwrap_or("dine"),
        app.as_ref().map(|x| x.client_id.as_str()).unwrap_or("?"),
    );
    if !a.yes {
        let ok = prompt("Give this role? [y/N] ")?.ok_or_else(|| {
            anyhow::anyhow!("pass --yes to give the role with no terminal to confirm at")
        })?;
        if !matches!(ok.as_str(), "y" | "Y" | "yes") {
            anyhow::bail!("nothing given");
        }
    }
    let r = ask(
        paths,
        &Request::AzureConnectFinish {
            id,
            scope,
            role,
            resources: a.resources,
            label: a.label,
            tags: a.tags,
        },
    )
    .await?;
    match r {
        Response::AzureConnectState {
            state,
            credential: Some(c),
            ..
        } if state == "connected" => {
            println!(
                "Connected {}. Grant it to an agent with --cred {}",
                c.name, c.name
            );
            Ok(())
        }
        Response::AzureConnectState { message, .. } => {
            anyhow::bail!(message.unwrap_or_else(|| "Azure did not connect".into()))
        }
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}
