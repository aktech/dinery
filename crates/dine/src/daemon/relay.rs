//! The fleet relay: `dine relay set` signs it into the fleet log, fleet
//! sync carries it to every machine, and each machine moves its endpoints
//! onto it and announces it. See docs/relay.md.

use super::Daemon;
use crate::net;
use dine_proto::Response;
use iroh::RelayUrl;
use std::sync::Arc;
use std::time::Duration;

/// How long a machine keeps its old relay after learning of a new one, so
/// the news reaches the other machines and the open apps (which reconnect
/// and read it from the fleet list) while they can still reach it there.
const MOVE_AFTER: Duration = Duration::from_secs(10);

impl Daemon {
    /// Owner only: points the whole fleet at `relay`, or back at the
    /// default relays.
    pub(super) fn set_relay(&self, relay: Option<String>) -> anyhow::Result<Response> {
        let relay = match relay {
            Some(r) => Some(net::check_fleet_relay(&r)?.to_string()),
            None => None,
        };
        self.fleet
            .lock()
            .unwrap()
            .set_relay(&self.identity, relay.as_deref(), super::now())?;
        self.save_fleet()?;
        tracing::info!(
            "fleet relay set to {}",
            relay.as_deref().unwrap_or("the default relays")
        );
        Ok(Response::Ok)
    }

    /// Dials another machine: through the fleet relay when this endpoint was
    /// built on one (`net::dial_addr`).
    pub(super) async fn dial(
        &self,
        m: &dine_proto::MachineInfo,
        alpn: &[u8],
    ) -> anyhow::Result<iroh::endpoint::Connection> {
        net::connect_via(&self.endpoint, m, alpn, self.dial_via.as_ref()).await
    }

    pub(super) fn fleet_relay(&self) -> Option<String> {
        self.fleet.lock().unwrap().relay()
    }

    /// The relays this machine should be on now.
    fn wanted_relays(&self) -> anyhow::Result<Vec<RelayUrl>> {
        net::relays(self.fleet_relay().as_deref())
    }

    /// Moves this machine onto the fleet relay when the log names other
    /// relays than its endpoints were built on. Called after every change
    /// of the log. The move is a restart in place: a live endpoint keeps
    /// every connection, and the peer paths it learned, on the old relay,
    /// so only new endpoints are sure to know nothing but the new one.
    pub(super) fn follow_relay(self: &Arc<Self>) {
        let d = self.clone();
        tokio::spawn(async move {
            let current = d.relays.lock().await;
            let Ok(wanted) = d.wanted_relays() else {
                return;
            };
            if same(&current, &wanted) {
                return;
            }
            tracing::info!("moving to relay {wanted:?} in {MOVE_AFTER:?}: dined restarts on it");
            // Devices reconnect at once and read the new relay from the
            // fleet list while this machine still answers on the old one.
            d.close_client_links();
            tokio::time::sleep(MOVE_AFTER).await;
            d.relay_moved.notify_one();
        });
    }

    /// Closes the connections of devices (not of machines, whose fleet
    /// sync may be under way), so they dial again.
    fn close_client_links(&self) {
        let fleet = self.fleet.lock().unwrap().members();
        let conns = self.connections.lock().unwrap();
        for (k, list) in conns.iter() {
            if fleet.clients.contains_key(k) {
                list.iter()
                    .for_each(|c| c.close(4u32.into(), b"relay moved"));
            }
        }
    }
}

fn same(a: &[RelayUrl], b: &[RelayUrl]) -> bool {
    a.len() == b.len() && a.iter().all(|r| b.contains(r))
}
