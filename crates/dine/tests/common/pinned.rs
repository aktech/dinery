//! A TLS client pinned to one certificate by its SHA-256, as the AWS
//! stack's reporter calls dine's connect callback.

use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A TLS client that accepts only the certificate whose SHA-256 is `pin`,
/// as the stack's Lambda does.
#[derive(Debug)]
struct Pinned(String, Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        match data_encoding::HEXLOWER.encode(&Sha256::digest(cert.as_ref())) == self.0 {
            true => Ok(rustls::client::danger::ServerCertVerified::assertion()),
            false => Err(rustls::Error::General("not the pinned certificate".into())),
        }
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.1.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.1.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

/// Sends `request` (raw HTTP) over TLS pinned to `pin`, offering the
/// connect callback's ALPN as the stack's reporter does; the status code.
pub async fn send(port: u16, pin: &str, request: String) -> Result<u16, String> {
    send_alpn(port, pin, &[dine::connect_callback::ALPN], request).await
}

/// [`send`], offering `alpn` (none: as a browser or the relay's clients).
pub async fn send_alpn(
    port: u16,
    pin: &str,
    alpn: &[&[u8]],
    request: String,
) -> Result<u16, String> {
    send_via("127.0.0.1", port, pin, alpn, request).await
}

/// [`send`] from the loopback address `from` (any of 127.0.0.0/8), as
/// another caller on the internet would.
#[allow(dead_code)]
pub async fn send_from(from: &str, port: u16, pin: &str, request: String) -> Result<u16, String> {
    send_via(from, port, pin, &[dine::connect_callback::ALPN], request).await
}

async fn send_via(
    from: &str,
    port: u16,
    pin: &str,
    alpn: &[&[u8]],
    request: String,
) -> Result<u16, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned(pin.to_owned(), provider)))
        .with_no_client_auth();
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    let sock = tokio::net::TcpSocket::new_v4().unwrap();
    sock.bind(format!("{from}:0").parse().unwrap()).unwrap();
    let tcp = sock
        .connect(format!("127.0.0.1:{port}").parse().unwrap())
        .await
        .unwrap();
    let mut tls = tokio_rustls::TlsConnector::from(Arc::new(cfg))
        .connect(ServerName::try_from("relay.example.com").unwrap(), tcp)
        .await
        .map_err(|e| e.to_string())?;
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tls.read_to_end(&mut out).await;
    let text = String::from_utf8_lossy(&out);
    Ok(text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0))
}

/// A raw `POST path` with a JSON `body`.
pub fn post(path: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nhost: relay.example.com\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}
