//! `dine web-config` and `dine device`: what the web app needs to know, and
//! adding a device, the way a device signs in.

use clap::Subcommand;
use dine::client::Client;
use dine::paths::Paths;
use dine_proto::{Request, Response};

#[derive(Subcommand)]
pub enum DeviceCmd {
    /// Admit a device by its key, as shown on the app's sign-in screen.
    Add {
        key: String,
        #[arg(long, default_value = "device")]
        name: String,
    },
    /// Sign this machine's CLI in as a device of the fleet, as the app's
    /// key is: makes its key the first time (0600, in dine's own state
    /// directory, which no sandbox may mount) and admits it through this
    /// machine. The CLI then signs what grants credentials as the app
    /// does, so `dine new --cred` works on a worker. Prints the key; remove
    /// it with dine revoke KEY. Revoking this machine removes it too.
    Key,
    /// Let in the device whose sign-in screen shows CODE (such as
    /// BCDF-GHJK), as Add a device does on a signed-in device: how the
    /// first browser or app of a fleet signs in. docs/pairing.md
    Approve { code: String },
}

async fn request(paths: &Paths, req: Request) -> anyhow::Result<Response> {
    Client::connect(&paths.socket).await?.request(&req).await
}

fn ok(r: Response) -> anyhow::Result<()> {
    match r {
        Response::Ok => Ok(()),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

pub async fn device(paths: &Paths, cmd: DeviceCmd) -> anyhow::Result<()> {
    match cmd {
        DeviceCmd::Add { key, name } => {
            ok(request(
                paths,
                Request::AddClient {
                    key,
                    name: name.clone(),
                },
            )
            .await?)?;
            println!(
                "{name} is signed in on every machine of this fleet. Remove it with dine revoke."
            );
        }
        DeviceCmd::Approve { code } => {
            let pairing = match request(paths, Request::PairLookup { code: code.clone() }).await? {
                Response::Pairing { pairing } => pairing,
                other => return ok(other),
            };
            ok(request(
                paths,
                Request::PairDecide {
                    code,
                    approve: true,
                },
            )
            .await?)?;
            println!(
                "{} ({}) is signed in on every machine of this fleet. Remove it with dine revoke {}.",
                pairing.name, pairing.key, pairing.key
            );
        }
        DeviceCmd::Key => {
            let key = dine::device_key::load_or_make(paths)?.public().to_string();
            let (machines, clients) = match request(paths, Request::Fleet).await? {
                Response::Fleet {
                    machines, clients, ..
                } => (machines, clients),
                other => return ok(other),
            };
            if !clients.iter().any(|c| c.id == key) {
                let here = machines.first().map_or("this machine", |m| m.name.as_str());
                let name = format!("CLI on {here}");
                ok(request(
                    paths,
                    Request::AddClient {
                        key: key.clone(),
                        name: name.clone(),
                    },
                )
                .await?)?;
                eprintln!("Signed in as {name}. Remove it with dine revoke {key}.");
            }
            println!("{key}");
        }
    }
    Ok(())
}

/// Prints the web app's config.json for this fleet.
pub async fn web_config(paths: &Paths, websocket: Option<String>) -> anyhow::Result<()> {
    match request(paths, Request::WebConfig).await? {
        Response::WebConfig {
            machines, relay, ..
        } => {
            let mut config = serde_json::json!({ "machines": machines });
            if let Some(r) = relay {
                config["relay"] = r.into();
            }
            if let Some(ws) = websocket {
                config["websocket"] = ws.into();
            }
            println!("{}", serde_json::to_string_pretty(&config)?);
            Ok(())
        }
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}
