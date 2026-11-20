//! `dine --on MACHINE`: every request of this CLI goes to another machine
//! of the fleet over iroh, the way the app reaches it: as the CLI's own
//! device (`crate::device_key`), so that machine checks it as it checks the
//! app (a current device of the fleet, the request allowed for a device)
//! and requests that grant are signed for it. Without a device key nothing
//! is sent.

use crate::client::Stream;
use crate::paths::Paths;
use dine_proto::{MachineInfo, Request, Response};
use iroh::endpoint::Connection;
use std::sync::OnceLock;

pub struct Remote {
    endpoint: iroh::Endpoint,
    /// From this machine's own fleet log, never from the machine itself.
    pub machine: MachineInfo,
    /// The control plane's id, from the same log.
    pub control_plane: Option<String>,
    via: Option<iroh::RelayUrl>,
    conn: tokio::sync::Mutex<Option<Connection>>,
}

static REMOTE: OnceLock<Remote> = OnceLock::new();

/// The machine requests go to, when `aim` chose one.
pub fn get() -> Option<&'static Remote> {
    REMOTE.get()
}

/// Sends every later request to `target` (a machine's name or id, as
/// `dine fleet` lists them). This machine itself needs no aiming.
pub async fn aim(paths: &Paths, target: &str) -> anyhow::Result<()> {
    let (machines, relay, control_plane) = match crate::client::Client::connect(&paths.socket)
        .await?
        .request(&Request::Fleet)
        .await?
    {
        Response::Fleet {
            machines,
            relay,
            control_plane,
            ..
        } => (machines, relay, control_plane),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    };
    let here = machines.first().map(|m| m.id.clone());
    let machine = machines
        .iter()
        .find(|m| m.id == target)
        .or_else(|| machines.iter().find(|m| m.name == target))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("no machine {target} in this fleet (see dine fleet)"))?;
    if Some(&machine.id) == here.as_ref() {
        return Ok(());
    }
    let key = crate::device_key::load(paths)?.ok_or_else(|| {
        anyhow::anyhow!(
            "reaching {} needs this CLI signed in as a device: run dine device key",
            machine.name
        )
    })?;
    let via = relay
        .as_deref()
        .map(crate::net::check_fleet_relay)
        .transpose()?;
    let endpoint =
        crate::net::client_endpoint_on(key, crate::net::relays(relay.as_deref())?).await?;
    let r = Remote {
        endpoint,
        machine,
        control_plane,
        via,
        conn: tokio::sync::Mutex::new(None),
    };
    REMOTE
        .set(r)
        .map_err(|_| anyhow::anyhow!("already aimed at a machine"))
}

/// Ends the connection, so the machine is told at once.
pub async fn close() {
    if let Some(r) = REMOTE.get() {
        if let Some(c) = r.conn.lock().await.take() {
            c.close(0u32.into(), b"done");
        }
        r.endpoint.close().await;
    }
}

impl Remote {
    /// A new request stream to the machine, on one connection kept open.
    pub(crate) async fn stream(&self) -> anyhow::Result<Box<dyn Stream>> {
        let mut conn = self.conn.lock().await;
        if let Some(c) = conn.as_ref()
            && let Ok(s) = crate::net::open_stream(c).await
        {
            return Ok(Box::new(s));
        }
        let c = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            crate::net::connect_via(
                &self.endpoint,
                &self.machine,
                crate::net::CLIENT_ALPN,
                self.via.as_ref(),
            ),
        )
        .await
        .map_err(|_| anyhow::anyhow!("{} did not answer within 20 s", self.machine.name))?
        .map_err(|e| anyhow::anyhow!("cannot reach {}: {e:#}", self.machine.name))?;
        let s = crate::net::open_stream(&c).await?;
        *conn = Some(c);
        Ok(Box::new(s))
    }
}
