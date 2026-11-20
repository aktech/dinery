//! The TLS identity dined serves sandbox host services with: made once per
//! machine and kept, so a sandbox's kubeconfig stays valid across dined
//! restarts, and trusted by a client that is given only its CA.

use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn a_client_trusting_the_ca_reaches_127_0_0_1_and_the_identity_is_kept() {
    let dir = std::env::temp_dir().join(format!("dine-service-tls-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tls = dine::service_tls::ServiceTls::load_or_make(&sealed_for(&dir), &dir).unwrap();
    assert!(
        tls.ca_pem.starts_with("-----BEGIN CERTIFICATE-----\n"),
        "{}",
        tls.ca_pem
    );
    let again = dine::service_tls::ServiceTls::load_or_make(&sealed_for(&dir), &dir).unwrap();
    assert_eq!(tls.ca_pem, again.ca_pem, "a restart keeps the same CA");
    // No private key is in the CA's PEM.
    assert!(!tls.ca_pem.contains("PRIVATE KEY"));

    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let acceptor = again.acceptor.clone();
    tokio::spawn(async move {
        let (c, _) = l.accept().await.unwrap();
        let mut s = acceptor.accept(c).await.unwrap();
        let mut b = [0u8; 4];
        s.read_exact(&mut b).await.unwrap();
        s.write_all(&b).await.unwrap();
        s.shutdown().await.unwrap();
    });
    let mut roots = rustls::RootCertStore::empty();
    use rustls::pki_types::pem::PemObject;
    roots
        .add(rustls::pki_types::CertificateDer::from_pem_slice(tls.ca_pem.as_bytes()).unwrap())
        .unwrap();
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
    let mut s = tokio_rustls::TlsConnector::from(Arc::new(cfg))
        .connect(name, tcp)
        .await
        .unwrap();
    s.write_all(b"ping").await.unwrap();
    let mut b = Vec::new();
    s.read_to_end(&mut b).await.unwrap();
    assert_eq!(b, b"ping");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Many sandboxes start at once and each needs the machine's placeholder
/// key: the first to write it wins, and every one gets that same key.
#[test]
fn a_file_made_once_by_many_at_once_is_the_same_for_all() {
    let dir = std::env::temp_dir().join(format!("dine-create-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("key");
    let got: Vec<Vec<u8>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..16u8)
            .map(|i| {
                let path = &path;
                s.spawn(move || dine::fsutil::create_once(path, &[i; 32]).unwrap())
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(got.iter().all(|k| k == &got[0]), "{got:?}");
    assert_eq!(std::fs::read(&path).unwrap(), got[0]);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "a temporary file was left"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Sandboxes starting together all load the machine's TLS identity at
/// once: every one gets it, and the same one.
#[test]
fn the_identity_made_by_many_at_once_is_one_identity() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("dine-service-tls-many-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sealed = sealed_for(&dir);
    let cas: Vec<String> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..16)
            .map(|_| {
                let (dir, sealed) = (&dir, &sealed);
                s.spawn(move || {
                    dine::service_tls::ServiceTls::load_or_make(sealed, dir)
                        .unwrap()
                        .ca_pem
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(cas.iter().all(|c| c == &cas[0]), "more than one CA");
    let again = dine::service_tls::ServiceTls::load_or_make(&sealed_for(&dir), &dir).unwrap();
    assert_eq!(
        again.ca_pem, cas[0],
        "the files on disk are another identity"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Sealed files for a test's own directory, with a key beside it.
fn sealed_for(dir: &std::path::Path) -> dine::state::Sealed {
    dine::state::Sealed::with_key_file(&dir.with_extension("key"), dir).unwrap()
}
