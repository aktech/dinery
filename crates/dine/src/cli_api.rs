//! `dine api [JSON]`: one request of the API the app uses (docs/api.md),
//! sent to this machine's dined as it is, the answer printed as JSON. What
//! grants is signed with the CLI's device key, as `dine new` does.

use dine::paths::Paths;
use dine_proto::{Request, Response};
use std::io::Read;
use std::process::ExitCode;

pub async fn run(paths: &Paths, json: Option<String>) -> anyhow::Result<ExitCode> {
    let text = match json {
        Some(j) => j,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    let value: serde_json::Value = serde_json::from_str(text.trim())
        .map_err(|e| anyhow::anyhow!("not a JSON request ({e}): see docs/api.md"))?;
    let req: Request = serde_json::from_value(value.clone())
        .map_err(|e| anyhow::anyhow!("not a request this dine knows: {e}"))?;
    match req {
        Request::Watch { .. } => return watch(paths, &req).await,
        Request::Attach { .. } | Request::Tunnel { .. } | Request::VoiceStream { .. } => {
            anyhow::bail!(
                "{} switches the stream to frames of its own: use dine attach or dine open",
                value["op"]
            )
        }
        _ => {}
    }
    let resp = dine::device_key::send_value(paths, value).await?;
    println!("{}", serde_json::to_string_pretty(&resp)?);
    Ok(match resp {
        Response::Error { .. } => ExitCode::FAILURE,
        _ => ExitCode::SUCCESS,
    })
}

/// One JSON line per event until dined ends the stream.
async fn watch(paths: &Paths, req: &Request) -> anyhow::Result<ExitCode> {
    use std::io::Write;
    let mut c = dine::client::Client::connect(&paths.socket).await?;
    let s = c.raw(req).await?;
    let mut out = std::io::stdout().lock();
    loop {
        let event: serde_json::Value = match dine::wire::read_frame(s).await {
            Ok(e) => e,
            Err(_) => return Ok(ExitCode::SUCCESS),
        };
        writeln!(out, "{event}")?;
        out.flush()?;
    }
}
