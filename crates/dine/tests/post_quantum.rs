//! Which key exchange dinery's connections negotiate
//! (docs/notes/post-quantum.md): X25519MLKEM768 between two current
//! builds, and still a connection, with X25519, when one end is a build
//! from before it.
use crate::common::fake::World;
use crate::common::udp_ports;
use dine::net::{self, CLIENT_ALPN, FLEET_ALPN};
use iroh::endpoint::{Connection, presets};
use iroh::{Endpoint, EndpointAddr, RelayMode, SecretKey};
use rustls::NamedGroup;
use std::sync::Arc;
use std::time::Duration;

/// `to`'s address on this host, without a relay.
fn direct(to: &Endpoint) -> EndpointAddr {
    let mut addr = EndpointAddr::new(to.id());
    for s in to.bound_sockets() {
        if s.is_ipv4() {
            addr = addr.with_ip_addr(([127, 0, 0, 1], s.port()).into());
        }
    }
    addr
}

/// An endpoint as builds before the post-quantum change made them:
/// iroh's ring provider.
async fn old(alpns: &[&[u8]]) -> Endpoint {
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::generate())
        .relay_mode(RelayMode::Disabled)
        .alpns(alpns.iter().map(|a| a.to_vec()).collect())
        .bind()
        .await
        .unwrap()
}

/// Connects `from` to `to` directly; the group each end reports.
async fn groups(from: &Endpoint, to: &Endpoint, alpn: &[u8]) -> (NamedGroup, NamedGroup) {
    let accept = tokio::spawn({
        let to = to.clone();
        async move { to.accept().await.unwrap().await.unwrap() }
    });
    let ours: Connection =
        tokio::time::timeout(Duration::from_secs(10), from.connect(direct(to), alpn))
            .await
            .expect("connect timed out")
            .unwrap();
    let theirs = tokio::time::timeout(Duration::from_secs(10), accept)
        .await
        .expect("accept timed out")
        .unwrap();
    (
        net::key_exchange(&ours).expect("the client's group"),
        net::key_exchange(&theirs).expect("the machine's group"),
    )
}

#[tokio::test]
async fn a_device_and_a_machine_agree_on_x25519mlkem768() {
    let machine = net::bind(SecretKey::generate(), vec![]).await.unwrap();
    let device = net::client_endpoint_on(SecretKey::generate(), vec![])
        .await
        .unwrap();
    assert_eq!(
        groups(&device, &machine, CLIENT_ALPN).await,
        (NamedGroup::X25519MLKEM768, NamedGroup::X25519MLKEM768)
    );
}

#[tokio::test]
async fn two_machines_agree_on_x25519mlkem768() {
    let a = net::bind(SecretKey::generate(), vec![]).await.unwrap();
    let b = net::bind(SecretKey::generate(), vec![]).await.unwrap();
    assert_eq!(
        groups(&a, &b, FLEET_ALPN).await,
        (NamedGroup::X25519MLKEM768, NamedGroup::X25519MLKEM768)
    );
}

/// During a rollout: an app or machine on the old build still reaches a
/// machine on this one, and the other way round.
#[tokio::test]
async fn old_and_new_builds_still_connect_with_x25519() {
    let machine = net::bind(SecretKey::generate(), vec![]).await.unwrap();
    let old_device = old(&[]).await;
    assert_eq!(
        groups(&old_device, &machine, CLIENT_ALPN).await,
        (NamedGroup::X25519, NamedGroup::X25519)
    );

    let old_machine = old(&[FLEET_ALPN]).await;
    let new_machine = net::bind(SecretKey::generate(), vec![]).await.unwrap();
    assert_eq!(
        groups(&new_machine, &old_machine, FLEET_ALPN).await,
        (NamedGroup::X25519, NamedGroup::X25519)
    );
}

/// A real dined: a device's connection is post-quantum on both ends, and
/// dined's log says so for each connection it accepts.
#[tokio::test]
async fn dined_logs_the_key_exchange_of_a_device_connection() {
    let w = World::start();
    let d = &w.d;
    let machine: iroh::PublicKey = d.machine().await.id.parse().unwrap();
    let phone = SecretKey::generate();
    d.add_device(&phone, "phone");
    let mut addr = EndpointAddr::new(machine);
    for p in udp_ports(d.pid()) {
        addr = addr.with_ip_addr(([127, 0, 0, 1], p).into());
    }
    let ep = net::client_endpoint(phone).await.unwrap();
    let conn = tokio::time::timeout(
        Duration::from_secs(10),
        ep.connect(addr.clone(), CLIENT_ALPN),
    )
    .await
    .expect("connect timed out")
    .unwrap();
    assert_eq!(net::key_exchange(&conn), Some(NamedGroup::X25519MLKEM768));
    // A key the fleet does not know is refused, and leaves no line: the
    // log is not for anyone who can reach the port to fill.
    let stranger = SecretKey::generate();
    let ep2 = net::client_endpoint(stranger.clone()).await.unwrap();
    let refused = async {
        let c = ep2.connect(addr.clone(), CLIENT_ALPN).await?;
        c.closed().await;
        anyhow::Ok(())
    };
    let _ = tokio::time::timeout(Duration::from_secs(10), refused).await;
    let said = "(dine/client/1): key exchange X25519MLKEM768";
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !d.log().contains(said) {
        assert!(
            std::time::Instant::now() < deadline,
            "no {said:?} in\n{}",
            d.log()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let stranger = format!("connection from {}", stranger.public().fmt_short());
    assert!(!d.log().contains(&stranger), "{stranger:?} in\n{}", d.log());
}

/// The group a server on `server` picks for a client on `client`, from the
/// client's first message: before any certificate is checked.
fn picked(
    client: rustls::ClientConfig,
    server: Arc<rustls::ServerConfig>,
    host: &str,
) -> NamedGroup {
    let name = rustls::pki_types::ServerName::try_from(host.to_owned()).unwrap();
    let mut c = rustls::ClientConnection::new(Arc::new(client), name).unwrap();
    let mut s = rustls::ServerConnection::new(server).unwrap();
    let mut hello = Vec::new();
    c.write_tls(&mut hello).unwrap();
    s.read_tls(&mut &hello[..]).unwrap();
    s.process_new_packets().unwrap();
    s.negotiated_key_exchange_group().unwrap().name()
}

/// A client that offers X25519MLKEM768, as OpenSSL 3.5, Go 1.24 and
/// browsers do.
fn pq_client() -> rustls::ClientConfig {
    rustls::ClientConfig::builder_with_provider(dine_tls::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth()
}

fn sealed_for(dir: &std::path::Path) -> dine::state::Sealed {
    dine::state::Sealed::with_key_file(&dir.with_extension("key"), dir).unwrap()
}

/// dined's TLS servers for sandboxes (the API guard, the host services)
/// take X25519MLKEM768 from a client that offers it.
#[test]
fn dineds_tls_servers_take_x25519mlkem768() {
    let dir = std::env::temp_dir().join(format!("dine-pq-{}-{}", std::process::id(), line!()));
    std::fs::create_dir_all(&dir).unwrap();
    let guard = dine::api_guard::GuardTls::load_or_make(&sealed_for(&dir), &dir).unwrap();
    assert_eq!(
        picked(
            pq_client(),
            guard.acceptor.config().clone(),
            "management.azure.com"
        ),
        NamedGroup::X25519MLKEM768
    );
    let services = dine::service_tls::ServiceTls::load_or_make(&sealed_for(&dir), &dir).unwrap();
    assert_eq!(
        picked(pq_client(), services.acceptor.config().clone(), "127.0.0.1"),
        NamedGroup::X25519MLKEM768
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// dined's HTTPS clients (Web Push, updates, registries, speech) offer
/// X25519MLKEM768 first, so a server that has it uses it.
#[test]
fn dineds_https_clients_offer_x25519mlkem768_first() {
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["push.example".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let server = rustls::ServerConfig::builder_with_provider(dine_tls::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
        )
        .unwrap();
    assert_eq!(
        picked(
            dine::push::tls_config().unwrap(),
            Arc::new(server),
            "push.example"
        ),
        NamedGroup::X25519MLKEM768
    );
}
