//! Full TLS 1.3 handshakes in memory between configs built on
//! `dine_tls::provider()` and on ring's own provider (an older dinery).

use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{
    ClientConfig, ClientConnection, NamedGroup, RootCertStore, ServerConfig, ServerConnection,
};
use std::sync::Arc;

#[allow(clippy::disallowed_methods)] // an older dinery, on purpose
fn old() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Handshakes a client on `client` with a server on `server`; the group
/// each side reports.
fn handshake(client: Arc<CryptoProvider>, server: Arc<CryptoProvider>) -> (NamedGroup, NamedGroup) {
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["machine.example".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(cert.der().clone()).unwrap();
    let s = ServerConfig::builder_with_provider(server)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert.der().to_vec())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    let c = ClientConfig::builder_with_provider(client)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from("machine.example").unwrap();
    let mut c = ClientConnection::new(Arc::new(c), name).unwrap();
    let mut s = ServerConnection::new(Arc::new(s)).unwrap();
    while c.is_handshaking() || s.is_handshaking() {
        let mut buf = Vec::new();
        while c.wants_write() {
            c.write_tls(&mut buf).unwrap();
        }
        s.read_tls(&mut &buf[..]).unwrap();
        s.process_new_packets().unwrap();
        let mut buf = Vec::new();
        while s.wants_write() {
            s.write_tls(&mut buf).unwrap();
        }
        c.read_tls(&mut &buf[..]).unwrap();
        c.process_new_packets().unwrap();
    }
    (
        c.negotiated_key_exchange_group().unwrap().name(),
        s.negotiated_key_exchange_group().unwrap().name(),
    )
}

#[test]
fn two_new_ends_agree_on_x25519mlkem768() {
    let groups = handshake(dine_tls::provider(), dine_tls::provider());
    assert_eq!(
        groups,
        (NamedGroup::X25519MLKEM768, NamedGroup::X25519MLKEM768)
    );
}

#[test]
fn a_new_client_falls_back_to_x25519_with_an_old_server() {
    assert_eq!(
        handshake(dine_tls::provider(), old()),
        (NamedGroup::X25519, NamedGroup::X25519)
    );
}

#[test]
fn an_old_client_still_connects_to_a_new_server() {
    assert_eq!(
        handshake(old(), dine_tls::provider()),
        (NamedGroup::X25519, NamedGroup::X25519)
    );
}
