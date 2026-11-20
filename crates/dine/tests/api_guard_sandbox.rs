//! A sandbox granted a Cloudflare token reaches Cloudflare's API through
//! dine's API guard: the guest names api.cloudflare.com 127.0.0.1 and
//! trusts the guard, msb is given no rule for that host, and a call that
//! would mint a new token is refused by dined before it leaves.

use crate::common;
use common::fake::World;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn add_cloudflare(w: &World) {
    let mut c = Command::new(common::BIN)
        .args(["cred", "add", "cloudflare", "--preset", "cloudflare"])
        .env("DINE_HOME", &w.d.home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all_sync(b"cloudflare-real-token-0123456789abcdef\n");
    assert!(c.wait().unwrap().success(), "{}", w.d.log());
}

trait WriteAllSync {
    fn write_all_sync(&mut self, b: &[u8]);
}
impl WriteAllSync for std::process::ChildStdin {
    fn write_all_sync(&mut self, b: &[u8]) {
        use std::io::Write;
        self.write_all(b).unwrap();
    }
}

#[tokio::test]
async fn a_sandboxs_cloudflare_calls_go_through_dines_guard() {
    let w = World::start_with(vec![(
        "DINE_TEST_GUEST".into(),
        common::guest_bin().display().to_string(),
    )]);
    let at = free_port();
    std::fs::write(w.msb.join("port-443"), at.to_string()).unwrap();
    add_cloudflare(&w);
    let id = w.d.new_agent(&[
        "deploy my worker",
        "--agent",
        "claude",
        "--cred",
        "cloudflare",
    ]);
    w.wait_running(&id).await;
    let guest = w.guest(&id);

    // The guest sends the API to its own loopback and trusts the guard.
    let hosts = std::fs::read_to_string(guest.join("etc/hosts")).unwrap_or_default();
    assert!(
        hosts.contains("127.0.0.1 api.cloudflare.com # dine api guard"),
        "{hosts}"
    );
    let ca =
        std::fs::read_to_string(guest.join("usr/local/share/ca-certificates/dine-api-guard.crt"))
            .unwrap_or_else(|e| panic!("no guard CA in the guest: {e}"));
    assert!(ca.contains("BEGIN CERTIFICATE"));
    // msb is given no rule for the host: it never puts the real token in.
    let saved = std::fs::read_to_string(
        w.msb
            .join("vms")
            .join(id.workspace.sandbox_name())
            .join("saved"),
    )
    .unwrap_or_default();
    assert!(!saved.contains("api.cloudflare.com"), "{saved}");

    // A call minting a new API token, as the sandbox makes it: refused by
    // dined, through the sandbox's port 443.
    let mut roots = rustls::RootCertStore::empty();
    use rustls::pki_types::pem::PemObject;
    for c in rustls::pki_types::CertificateDer::pem_slice_iter(ca.as_bytes()) {
        roots.add(c.unwrap()).unwrap();
    }
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let mut answer = String::new();
    for _ in 0..100 {
        let Ok(tcp) = tokio::net::TcpStream::connect(("127.0.0.1", at)).await else {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            continue;
        };
        let Ok(mut t) = tokio_rustls::TlsConnector::from(Arc::new(cfg.clone()))
            .connect("api.cloudflare.com".try_into().unwrap(), tcp)
            .await
        else {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            continue;
        };
        t.write_all(b"POST /client/v4/user/tokens HTTP/1.1\r\nhost: api.cloudflare.com\r\nauthorization: Bearer $MSB_X\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
            .await
            .unwrap();
        let mut out = Vec::new();
        let _ = t.read_to_end(&mut out).await;
        answer = String::from_utf8_lossy(&out).into_owned();
        break;
    }
    assert!(
        answer.starts_with("HTTP/1.1 403"),
        "{answer}\n{}",
        w.d.log()
    );
    assert!(answer.contains("credential"), "{answer}");
}
