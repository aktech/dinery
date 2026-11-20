//! The access check a self-hosted iroh-relay asks before it lets an
//! endpoint use it (`access.http` in its config). iroh-relay 1.4.1 sends
//! `POST <url>` with the endpoint id in `X-Iroh-Endpoint-Id` (and, for
//! older servers, `X-Iroh-NodeId`), and admits the endpoint only on a
//! `200` whose body is exactly `true`. See docs/relay.md.
//!
//! The answer is read from the fleet log at every check, so a key revoked
//! anywhere in the fleet is refused from the moment the log reaches this
//! machine. It listens on loopback only: the relay runs beside dined.

use crate::lan_open::{header, read_head};
use iroh::PublicKey;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

/// The path the relay's config points at.
pub const PATH: &str = "/relay-access";

/// Whether a key may use the relay.
pub type Admits = Arc<dyn Fn(&PublicKey) -> bool + Send + Sync>;

/// The address to listen on, refused unless it is a loopback address.
pub fn listen_addr(addr: &str) -> anyhow::Result<SocketAddr> {
    let a: SocketAddr = addr.parse().map_err(|_| {
        anyhow::anyhow!("relay access: {addr:?} is not an address like 127.0.0.1:7436")
    })?;
    if !a.ip().is_loopback() {
        anyhow::bail!(
            "relay access: {a} is not a loopback address; it answers who is in the fleet, so it listens on 127.0.0.1 or [::1] only"
        );
    }
    Ok(a)
}

pub async fn serve(listener: TcpListener, admits: Admits) {
    loop {
        let Ok((conn, _)) = listener.accept().await else {
            continue;
        };
        let admits = admits.clone();
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_secs(5), answer(conn, &admits)).await;
        });
    }
}

async fn answer(mut conn: TcpStream, admits: &Admits) -> std::io::Result<()> {
    let allowed = match read_head(&mut conn).await {
        Ok(head) => allows(&head, admits),
        Err(_) => false,
    };
    let (status, body) = match allowed {
        true => ("200 OK", "true"),
        false => ("403 Forbidden", "false"),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    conn.write_all(reply.as_bytes()).await?;
    conn.shutdown().await
}

/// A POST to [`PATH`] naming one endpoint id that the fleet admits.
fn allows(head: &[u8], admits: &Admits) -> bool {
    let Ok(text) = std::str::from_utf8(head) else {
        return false;
    };
    let mut line = text.lines().next().unwrap_or("").split(' ');
    let request = (line.next(), line.next(), line.next(), line.next());
    if !matches!(
        request,
        (
            Some("POST"),
            Some(PATH),
            Some("HTTP/1.1" | "HTTP/1.0"),
            None
        )
    ) {
        return false;
    }
    let Some(key) = header(head, "x-iroh-endpoint-id").and_then(|v| v.parse::<PublicKey>().ok())
    else {
        return false;
    };
    // The older header, when sent, must name the same key.
    let older = header(head, "x-iroh-nodeid");
    if older.is_some_and(|o| o.parse::<PublicKey>().ok() != Some(key)) {
        return false;
    }
    admits(&key)
}

/// Keys the fleet does not know, let onto the relay so a new device can
/// ask to join on the pair ALPN (docs/pairing.md): browsers and the iPhone
/// app reach a machine only through its relay. Few at once, each for as
/// long as the code it asks for lasts; dined itself decides the rest.
#[derive(Default)]
pub struct Guests(std::sync::Mutex<std::collections::HashMap<PublicKey, u64>>);

impl Guests {
    /// Whether `key` may get on at `now` (ms): already a guest, or a slot is free.
    pub fn admit(&self, key: &PublicKey, now: u64) -> bool {
        use crate::handoff_auth::{DEVICE_TTL_MS, MAX_PAIRING};
        let mut g = self.0.lock().unwrap();
        g.retain(|_, since| now < *since + DEVICE_TTL_MS);
        if g.contains_key(key) {
            return true;
        }
        if g.len() >= MAX_PAIRING {
            return false;
        }
        g.insert(*key, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff_auth::{DEVICE_TTL_MS, MAX_PAIRING};

    fn key() -> PublicKey {
        iroh::SecretKey::generate().public()
    }

    #[test]
    fn a_few_keys_the_fleet_does_not_know_get_on_to_ask_to_join() {
        let g = Guests::default();
        let keys: Vec<_> = (0..MAX_PAIRING).map(|_| key()).collect();
        for k in &keys {
            assert!(g.admit(k, 0));
        }
        // No more while those still may ask; each one already on, again.
        assert!(!g.admit(&key(), 1));
        assert!(g.admit(&keys[0], 1));
        // Once their codes could have run out, others get on.
        assert!(g.admit(&key(), DEVICE_TTL_MS));
    }
}
