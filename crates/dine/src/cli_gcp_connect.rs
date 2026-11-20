//! `dine connect gcp`: Connect Google Cloud from a terminal. The machine
//! answers with Google's consent page; the owner opens it, agrees, and
//! pastes back the address Google sent the browser to. The machine then
//! sets the project up with no key kept and this follows each step.

use clap::Args;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::{Request, Response};
use std::io::BufRead;

#[derive(Args)]
pub struct GcpArgs {
    /// The project's id, such as demo-project.
    #[arg(long)]
    project: String,
    /// What agents may do: read-only (roles/viewer), cloud-run (deploy to
    /// Cloud Run, as a runtime service account of its own) or storage
    /// (Cloud Storage objects, roles/storage.objectUser).
    #[arg(long)]
    preset: Option<String>,
    /// A role to grant on the project as well (roles/logging.viewer, or a
    /// custom projects/P/roles/NAME); repeat for several.
    #[arg(long = "role")]
    roles: Vec<String>,
    /// The Google OAuth client to sign in through, by id (dine connect client ls); default: the default one.
    #[arg(long)]
    client: Option<String>,
    /// A tag for the account; repeat for several.
    #[arg(long = "tag")]
    tags: Vec<String>,
}

async fn ask(paths: &Paths, req: &Request) -> anyhow::Result<Response> {
    match Client::connect(&paths.socket).await?.request(req).await? {
        Response::Error { message } => anyhow::bail!(message),
        r => Ok(r),
    }
}

/// The state and code (or error) in the address Google sent the browser to.
pub fn parse_return(address: &str) -> Option<(String, Option<String>, Option<String>)> {
    let q = address.trim().split_once('?')?.1;
    let q = q.split('#').next().unwrap_or(q);
    let mut state = None;
    let (mut code, mut error) = (None, None);
    for (k, v) in form_urlencoded::parse(q.as_bytes()) {
        match &*k {
            "state" => state = Some(v.into_owned()),
            "code" => code = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    Some((state?, code, error)).filter(|(_, c, e)| c.is_some() || e.is_some())
}

pub async fn run(paths: &Paths, a: GcpArgs) -> anyhow::Result<()> {
    let providers = match ask(paths, &Request::ConnectorList).await? {
        Response::Connectors { providers, .. } => providers,
        other => anyhow::bail!("unexpected reply {other:?}"),
    };
    let clients = providers
        .into_iter()
        .find(|p| p.provider.id == "google")
        .map(|p| p.clients)
        .unwrap_or_default();
    let client = match &a.client {
        Some(id) => clients.iter().find(|c| &c.id == id),
        None => clients.first(),
    }
    .ok_or_else(|| {
        anyhow::anyhow!(
            "Connect Google Cloud signs in once through your Google OAuth client: add one with dine connect client add google --client-id ID --redirect-uri URI"
        )
    })?;
    let r = ask(
        paths,
        &Request::GcpConnectBegin {
            project_id: a.project.clone(),
            preset: a.preset.clone(),
            roles: a.roles.clone(),
            client: Some(client.id.clone()),
            redirect_uri: client.redirect_uri.clone(),
            tags: a.tags.clone(),
        },
    )
    .await?;
    let Response::GcpConnectStart { id, url } = r else {
        anyhow::bail!("unexpected reply {r:?}");
    };
    println!("In project {} dine will make:", a.project);
    println!(
        "  - a workload identity pool and OIDC provider that trust only dine's own key (no Google key is made)"
    );
    println!("  - a service account only dine may act as");
    let preset = dine::gcp_setup::PRESETS
        .iter()
        .find(|p| Some(p.id) == a.preset.as_deref());
    let mut roles: Vec<String> = preset
        .map(|p| p.roles.iter().map(|r| r.to_string()).collect())
        .unwrap_or_default();
    roles.extend(a.roles.iter().cloned());
    if let Some(p) = preset.filter(|p| !p.own_role.is_empty()) {
        println!(
            "  - a role of dine's own in the project, with only {}",
            p.own_role.join(", ")
        );
    }
    println!("  - the roles {} for it, on the project", roles.join(", "));
    if dine::gcp_setup::PRESETS
        .iter()
        .any(|p| Some(p.id) == a.preset.as_deref() && p.runtime)
    {
        println!(
            "  - a runtime service account with no roles that Cloud Run services are deployed as, which dine's service account may act as (that one only)"
        );
    }
    println!(
        "Before anything is made, dine reads each role's permissions from Google and stops if one could change IAM, act as other service accounts or mint credentials."
    );
    println!(
        "Google will ask you, once, for access to Google Cloud (cloud-platform); dine uses it only for this and revokes it at once."
    );
    println!();
    println!("Open this address, agree, then paste the address Google sends you back to:");
    println!("{url}");
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let (state, code, error) = parse_return(&line).ok_or_else(|| {
        anyhow::anyhow!(
            "that is not the address Google sent you back to (it starts with {} and holds state and code)",
            client.redirect_uri
        )
    })?;
    match ask(paths, &Request::ConnectFinish { state, code, error }).await? {
        Response::CloudConnecting { .. } => {}
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
    let mut said = 0;
    loop {
        let r = ask(paths, &Request::GcpConnectStatus { id: id.clone() }).await?;
        let Response::CloudConnectState {
            state,
            message,
            steps,
            cleanup,
            credential,
        } = r
        else {
            anyhow::bail!("unexpected reply {r:?}");
        };
        for s in steps.iter().skip(said) {
            println!("- {s}");
        }
        said = said.max(steps.len());
        match state.as_str() {
            "connected" => {
                let name = credential.map(|c| c.id).unwrap_or_default();
                println!("Connected {name}. Give it to an agent with: dine new --cred {name} ...");
                return Ok(());
            }
            "failed" => {
                if !cleanup.is_empty() {
                    eprintln!("What was made stays in the project; to remove it:");
                    for c in &cleanup {
                        eprintln!("  {c}");
                    }
                }
                anyhow::bail!(message.unwrap_or_else(|| "Connect Google Cloud failed".into()));
            }
            _ => tokio::time::sleep(std::time::Duration::from_secs(2)).await,
        }
    }
}
