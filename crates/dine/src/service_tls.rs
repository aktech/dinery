//! The TLS identity of a sandbox's host services (`services`): kubectl
//! sends its token only over TLS, so dined answers the guest's service
//! ports with a certificate for 127.0.0.1, issued by a CA of its own that
//! the sandbox's kubeconfig names. Made once per machine, kept 0600 under
//! `service-tls/` in the data directory. Neither key ever enters a sandbox.

use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose, SanType};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct ServiceTls {
    pub acceptor: tokio_rustls::TlsAcceptor,
    /// The CA a sandbox trusts for its service ports, PEM.
    pub ca_pem: String,
}

pub(crate) fn pem(label: &str, der: &[u8]) -> String {
    let b64 = data_encoding::BASE64.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).expect("base64 is ASCII"));
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

impl ServiceTls {
    /// The machine's service identity, made the first time.
    pub fn load_or_make(sealed: &crate::state::Sealed, data: &Path) -> anyhow::Result<ServiceTls> {
        let dir = data.join("service-tls");
        let (ca, cert, key) = (
            dir.join("ca.der"),
            dir.join("cert.der"),
            dir.join("key.der"),
        );
        // The key is sealed (`crate::state::Sealed`); one that does not open
        // is made again with its certificates.
        let read = || -> anyhow::Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
            Ok((
                std::fs::read(&ca)?,
                std::fs::read(&cert)?,
                sealed
                    .read(&key)?
                    .ok_or_else(|| anyhow::anyhow!("no key"))?,
            ))
        };
        // One at a time: sandboxes starting together would otherwise each
        // make an identity and write their three files over each other's.
        static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let (ca_der, cert_der, key_der) = {
            let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
            match read() {
                Ok(v) => v,
                Err(_) => {
                    let made = make()?;
                    std::fs::create_dir_all(&dir)?;
                    crate::fsutil::write_private(&ca, &made.0)?;
                    crate::fsutil::write_private(&cert, &made.1)?;
                    sealed.write(&key, &made.2)?;
                    made
                }
            }
        };
        let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert_der)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der)),
        )?;
        Ok(ServiceTls {
            acceptor: tokio_rustls::TlsAcceptor::from(Arc::new(cfg)),
            ca_pem: pem("CERTIFICATE", &ca_der),
        })
    }
}

/// A CA, and a certificate for 127.0.0.1 it issued: (CA, cert, cert's key).
fn make() -> anyhow::Result<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let ca_key = KeyPair::generate()?;
    let mut ca = CertificateParams::new(Vec::<String>::new())?;
    ca.distinguished_name
        .push(rcgen::DnType::CommonName, "dine sandbox services CA");
    ca.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca_cert = ca.self_signed(&ca_key)?;
    let issuer = Issuer::new(ca, ca_key);
    let key = KeyPair::generate()?;
    let mut leaf = CertificateParams::new(Vec::<String>::new())?;
    leaf.distinguished_name
        .push(rcgen::DnType::CommonName, "dine sandbox services");
    leaf.subject_alt_names = vec![
        SanType::IpAddress(std::net::Ipv4Addr::LOCALHOST.into()),
        SanType::DnsName("localhost".try_into()?),
    ];
    leaf.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let cert = leaf.signed_by(&key, &issuer)?;
    Ok((
        ca_cert.der().to_vec(),
        cert.der().to_vec(),
        key.serialize_der(),
    ))
}
