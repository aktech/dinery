//! HTTPS that msb opens to a host it swaps a credential in for: msb has
//! already ended the sandbox's own TLS and begun its own to the host
//! (that is how it puts the real value in), so the egress proxy can end
//! that one in turn and read each request: its method, path, answer and
//! the credential in it, by name. msb trusts the proxy's CA for this
//! (`SSL_CERT_FILE`, set by dined: the host's roots and this CA); the
//! proxy checks the host's real certificate itself. Nothing of a request
//! but its method, its path with every query value replaced, its status
//! and its size is kept, and a credential only as the name of the one
//! whose value it carried.

use super::{Egress, Entry};
use crate::netlog::now_ms;
use dine_proto::netaudit::{Event, redact_path};
use http_body_util::BodyExt;
use hyper::body::{Body, Frame, Incoming};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

const HANDSHAKE: Duration = Duration::from_secs(20);

/// What the proxy is handed when it starts (on its stdin, never on disk in
/// the clear): its CA and the key credential values are tagged with.
#[derive(Clone, Serialize, Deserialize)]
pub struct Material {
    /// The CA certificate and its PKCS#8 key, DER, base64.
    pub ca_cert: String,
    pub ca_key: String,
    /// 32 bytes, base64: `tag` is HMAC-SHA256 under it.
    pub tag_key: String,
}

impl Material {
    /// A new CA (for 10 years) and tag key.
    pub fn make() -> anyhow::Result<Material> {
        let key = rcgen::KeyPair::generate()?;
        let cert = ca_params()?.self_signed(&key)?;
        let mut tag_key = [0u8; 32];
        getrandom::fill(&mut tag_key)?;
        let b64 = |b: &[u8]| data_encoding::BASE64.encode(b);
        Ok(Material {
            ca_cert: b64(cert.der()),
            ca_key: b64(&key.serialize_der()),
            tag_key: b64(&tag_key),
        })
    }

    /// The CA certificate, PEM.
    pub fn ca_pem(&self) -> anyhow::Result<String> {
        let der = data_encoding::BASE64.decode(self.ca_cert.as_bytes())?;
        let b64 = data_encoding::BASE64.encode(&der);
        let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
        for line in b64.as_bytes().chunks(64) {
            pem.push_str(std::str::from_utf8(line).expect("base64"));
            pem.push('\n');
        }
        pem.push_str("-----END CERTIFICATE-----\n");
        Ok(pem)
    }

    /// The key the network audit log's chains are made with, from the tag
    /// key: the proxy and dined hold it, nothing on disk in the clear does.
    pub fn log_key(&self) -> anyhow::Result<crate::netlog::LogKey> {
        Ok(crate::netlog::LogKey(
            tag(&self.tag_key()?, b"dine network audit log chain").into_bytes(),
        ))
    }

    pub fn tag_key(&self) -> anyhow::Result<Vec<u8>> {
        Ok(data_encoding::BASE64.decode(self.tag_key.as_bytes())?)
    }
}

impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Material { .. }")
    }
}

fn ca_params() -> anyhow::Result<rcgen::CertificateParams> {
    use rcgen::{BasicConstraints, CertificateParams, IsCa, KeyUsagePurpose};
    let mut ca = CertificateParams::new(Vec::<String>::new())?;
    ca.distinguished_name
        .push(rcgen::DnType::CommonName, "dine egress audit CA");
    ca.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    ca.not_before = rcgen::date_time_ymd(2026, 1, 1);
    ca.not_after = rcgen::date_time_ymd(2036, 1, 1);
    Ok(ca)
}

/// HMAC-SHA256 of `value` under `key`, hex: how the registry names a
/// credential's value without holding it.
pub fn tag(key: &[u8], value: &[u8]) -> String {
    use hmac::{KeyInit, Mac};
    let mut m = <hmac::Hmac<sha2::Sha256> as KeyInit>::new_from_slice(key).expect("any key length");
    m.update(value);
    m.finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The proxy's CA, ready to sign, and where it reaches hosts.
pub struct Keys {
    issuer: rcgen::Issuer<'static, rcgen::KeyPair>,
    tag_key: Vec<u8>,
    servers: Mutex<HashMap<String, Arc<rustls::ServerConfig>>>,
    upstream: Arc<rustls::ClientConfig>,
}

impl Keys {
    pub fn new(m: &Material) -> anyhow::Result<Keys> {
        let key_der = data_encoding::BASE64.decode(m.ca_key.as_bytes())?;
        let key = rcgen::KeyPair::try_from(key_der.as_slice())?;
        let issuer = rcgen::Issuer::new(ca_params()?, key);
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let upstream = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
        Ok(Keys {
            issuer,
            tag_key: m.tag_key()?,
            servers: Mutex::default(),
            upstream: Arc::new(upstream),
        })
    }

    /// The same, reaching hosts with `upstream` (tests).
    #[cfg(test)]
    pub fn with_upstream(mut self, upstream: rustls::ClientConfig) -> Keys {
        self.upstream = Arc::new(upstream);
        self
    }

    pub fn tag(&self, value: &[u8]) -> String {
        tag(&self.tag_key, value)
    }

    /// A TLS server for `host`, its certificate issued now or earlier.
    fn server(&self, host: &str) -> anyhow::Result<Arc<rustls::ServerConfig>> {
        if let Some(s) = self.servers.lock().unwrap().get(host) {
            return Ok(s.clone());
        }
        let key = rcgen::KeyPair::generate()?;
        let mut leaf = rcgen::CertificateParams::new(vec![host.to_string()])?;
        leaf.distinguished_name
            .push(rcgen::DnType::CommonName, host);
        leaf.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
        let cert = leaf.signed_by(&key, &self.issuer)?;
        let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert.der().to_vec())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )?;
        let cfg = Arc::new(cfg);
        let mut all = self.servers.lock().unwrap();
        if all.len() > 1024 {
            all.clear();
        }
        all.insert(host.to_string(), cfg.clone());
        Ok(cfg)
    }
}

/// Whether `host` is one of `patterns` (a name, or `*.` and a suffix).
pub fn wanted(host: &str, patterns: &[String]) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    patterns.iter().any(|p| {
        let p = p.trim_end_matches('.').to_ascii_lowercase();
        match p.strip_prefix("*.") {
            Some(suffix) => h.ends_with(&format!(".{suffix}")),
            None => h == p,
        }
    })
}

/// The credential whose value a request's headers carry, by name: each
/// header's value whole, after a `Bearer `/`token ` scheme, and both
/// halves of HTTP Basic, tagged and looked up in `creds` (tag, name).
pub fn credential_in(
    headers: &hyper::HeaderMap,
    keys: &Keys,
    creds: &[(String, String)],
) -> Option<String> {
    if creds.is_empty() {
        return None;
    }
    let find = |v: &[u8]| {
        let t = keys.tag(v);
        creds
            .iter()
            .find(|(tag, _)| *tag == t)
            .map(|(_, n)| n.clone())
    };
    for v in headers.values() {
        let v = v.as_bytes();
        if let Some(n) = find(v) {
            return Some(n);
        }
        let Some(space) = v.iter().position(|b| *b == b' ') else {
            continue;
        };
        let (scheme, rest) = (&v[..space], v[space + 1..].trim_ascii());
        if let Some(n) = find(rest) {
            return Some(n);
        }
        if scheme.eq_ignore_ascii_case(b"basic")
            && let Ok(plain) = data_encoding::BASE64.decode(rest)
            && let Some(colon) = plain.iter().position(|b| *b == b':')
            && let Some(n) = find(&plain[colon + 1..]).or_else(|| find(&plain[..colon]))
        {
            return Some(n);
        }
    }
    None
}

/// A stream that gives `head` before what `inner` reads.
struct Prefixed<S> {
    head: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S: AsyncRead + Unpin> AsyncRead for Prefixed<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.at < self.head.len() {
            let n = (self.head.len() - self.at).min(buf.remaining());
            let at = self.at;
            buf.put_slice(&self.head[at..at + n]);
            self.at += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Prefixed<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// A body that counts its bytes, and calls `done` once with the count
/// when it ends or is dropped.
struct Counted<B> {
    inner: B,
    n: Arc<AtomicU64>,
    done: Option<Box<dyn FnOnce(u64) + Send>>,
}

impl<B> Counted<B> {
    fn new(inner: B, n: Arc<AtomicU64>, done: Option<Box<dyn FnOnce(u64) + Send>>) -> Self {
        Counted { inner, n, done }
    }
    fn finish(&mut self) {
        if let Some(d) = self.done.take() {
            d(self.n.load(Ordering::Relaxed));
        }
    }
}

impl<B> Drop for Counted<B> {
    fn drop(&mut self) {
        self.finish();
    }
}

impl<B: Body + Unpin> Body for Counted<B> {
    type Data = B::Data;
    type Error = B::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let r = Pin::new(&mut self.inner).poll_frame(cx);
        match &r {
            Poll::Ready(Some(Ok(f))) => {
                if let Some(d) = f.data_ref() {
                    self.n
                        .fetch_add(hyper::body::Buf::remaining(d) as u64, Ordering::Relaxed);
                }
            }
            Poll::Ready(None) | Poll::Ready(Some(Err(_))) => self.finish(),
            Poll::Pending => {}
        }
        r
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
}

type Out = http_body_util::combinators::UnsyncBoxBody<
    hyper::body::Bytes,
    Box<dyn std::error::Error + Send + Sync>,
>;

/// One terminated connection: who it is for and where it goes.
struct Conn {
    egress: Arc<Egress>,
    entry: Entry,
    keys: Arc<Keys>,
    id: u64,
    host: String,
    dst: SocketAddr,
    send: tokio::sync::Mutex<hyper::client::conn::http1::SendRequest<Counted<Incoming>>>,
}

/// Ends msb's TLS for `host` (its ClientHello in `head`), opens the
/// proxy's own to the host over `upstream`, and passes each request on,
/// logging it. The bytes each way are counted for the connection's record.
#[allow(clippy::too_many_arguments)]
pub async fn serve<C, U>(
    egress: Arc<Egress>,
    entry: Entry,
    keys: Arc<Keys>,
    id: u64,
    host: String,
    client: C,
    head: Vec<u8>,
    upstream: U,
    dst: SocketAddr,
) -> anyhow::Result<()>
where
    C: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    U: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let name = ServerName::try_from(host.clone())?;
    let up = tokio::time::timeout(
        HANDSHAKE,
        tokio_rustls::TlsConnector::from(keys.upstream.clone()).connect(name, upstream),
    )
    .await
    .map_err(|_| anyhow::anyhow!("the host's TLS handshake timed out"))??;
    let server = keys.server(&host)?;
    let down = tokio::time::timeout(
        HANDSHAKE,
        tokio_rustls::TlsAcceptor::from(server).accept(Prefixed {
            head,
            at: 0,
            inner: client,
        }),
    )
    .await
    .map_err(|_| anyhow::anyhow!("msb's TLS handshake timed out"))??;
    let (send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(up)).await?;
    tokio::spawn(async move {
        let _ = conn.with_upgrades().await;
    });
    let c = Arc::new(Conn {
        egress,
        entry,
        keys,
        id,
        host,
        dst,
        send: tokio::sync::Mutex::new(send),
    });
    let svc = hyper::service::service_fn(move |req| {
        let c = c.clone();
        async move { Ok::<_, std::convert::Infallible>(c.pass(req).await) }
    });
    hyper::server::conn::http1::Builder::new()
        .serve_connection(TokioIo::new(down), svc)
        .with_upgrades()
        .await?;
    Ok(())
}

impl Conn {
    async fn pass(self: &Arc<Self>, mut req: Request<Incoming>) -> Response<Out> {
        let start = Instant::now();
        let method = req.method().to_string();
        let path = redact_path(req.uri().path_and_query().map_or("/", |p| p.as_str()));
        let credential = credential_in(req.headers(), &self.keys, &self.entry.creds_by_tag());
        let up = Arc::new(AtomicU64::new(0));
        let down_upgrade = req
            .headers()
            .contains_key(hyper::header::UPGRADE)
            .then(|| hyper::upgrade::on(&mut req));
        let (parts, body) = req.into_parts();
        let req = Request::from_parts(parts, Counted::new(body, up.clone(), None));
        let record = {
            let me = self.clone();
            let (method, path, credential, up) =
                (method.clone(), path.clone(), credential.clone(), up.clone());
            move |status: Option<u16>, down: u64| {
                me.egress.record(
                    &me.entry,
                    now_ms(),
                    Event::Http {
                        conn: me.id,
                        host: me.host.clone(),
                        dst_ip: me.dst.ip().to_string(),
                        dst_port: me.dst.port(),
                        method,
                        path,
                        status,
                        up: up.load(Ordering::Relaxed),
                        down,
                        dur_ms: start.elapsed().as_millis() as u64,
                        credential,
                        via: "egress".into(),
                    },
                )
            }
        };
        let sent = {
            let mut send = self.send.lock().await;
            match send.ready().await {
                Ok(()) => send.send_request(req).await,
                Err(e) => Err(e),
            }
        };
        let mut resp = match sent {
            Ok(r) => r,
            Err(e) => {
                record(None, 0);
                tracing::debug!(host = %self.host, %e, "passing a request on");
                return Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .body(
                        http_body_util::Full::new(hyper::body::Bytes::from_static(
                            b"dine: the host did not answer",
                        ))
                        .map_err(|never| match never {})
                        .boxed_unsync(),
                    )
                    .expect("static response");
            }
        };
        let status = resp.status().as_u16();
        if resp.status() == StatusCode::SWITCHING_PROTOCOLS
            && let Some(down) = down_upgrade
        {
            let upstream = hyper::upgrade::on(&mut resp);
            tokio::spawn(async move {
                if let (Ok(d), Ok(u)) = (down.await, upstream.await) {
                    let (mut a, mut b) = (TokioIo::new(d), TokioIo::new(u));
                    let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
                }
            });
        }
        let (parts, body) = resp.into_parts();
        let done: Box<dyn FnOnce(u64) + Send> = Box::new(move |down| record(Some(status), down));
        let body = Counted::new(body, Arc::new(AtomicU64::new(0)), Some(done))
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
            .boxed_unsync();
        Response::from_parts(parts, body)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn keys() -> (Keys, Material) {
        let m = Material::make().unwrap();
        (Keys::new(&m).unwrap(), m)
    }

    #[test]
    fn a_credential_is_named_by_its_value_wherever_a_header_carries_it() {
        let (k, _) = keys();
        let creds = vec![(k.tag(b"ghp_realvalue"), "github".to_string())];
        let named = |name: &str, value: &str| {
            let mut h = hyper::HeaderMap::new();
            h.insert(
                hyper::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
            credential_in(&h, &k, &creds)
        };
        assert_eq!(
            named("authorization", "Bearer ghp_realvalue").as_deref(),
            Some("github")
        );
        assert_eq!(
            named("authorization", "token ghp_realvalue").as_deref(),
            Some("github")
        );
        assert_eq!(
            named("x-api-key", "ghp_realvalue").as_deref(),
            Some("github")
        );
        let basic = data_encoding::BASE64.encode(b"x-access-token:ghp_realvalue");
        assert_eq!(
            named("authorization", &format!("Basic {basic}")).as_deref(),
            Some("github")
        );
        assert_eq!(named("authorization", "Bearer ghp_other"), None);
    }

    #[test]
    fn hosts_match_names_and_wildcards_only() {
        let p = vec!["api.github.com".to_string(), "*.googleapis.com".to_string()];
        assert!(wanted("API.github.com.", &p));
        assert!(wanted("storage.googleapis.com", &p));
        assert!(!wanted("googleapis.com", &p));
        assert!(!wanted("github.com", &p));
    }

    #[test]
    fn the_ca_reads_back_from_what_dined_hands_over() {
        let (_, m) = keys();
        let back: Material = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert!(Keys::new(&back).is_ok());
        assert!(
            m.ca_pem()
                .unwrap()
                .starts_with("-----BEGIN CERTIFICATE-----\n")
        );
        assert_eq!(
            format!("{m:?}"),
            "Material { .. }",
            "no key in debug output"
        );
    }
}
