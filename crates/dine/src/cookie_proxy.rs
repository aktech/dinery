//! A sandbox's Chrome on a Chrome profile is signed in through this proxy,
//! on the host, so no cookie of the profile ever enters the sandbox.
//!
//! Chrome is started with a PAC file this proxy serves
//! (`--proxy-pac-url`): requests to the profile's sites come here, the
//! rest go out as before. A site's HTTPS is ended here with a certificate
//! made for it under one key of dine's, which that Chrome alone is told to
//! accept (`--ignore-certificate-errors-spki-list`, the key's SPKI hash);
//! the request then goes on to the site over TLS checked against the
//! public roots. On the way, the profile's cookies (`crate::cookie_jar`,
//! held on the host) are added to the request, by a browser's rules, and
//! every `Set-Cookie` of the answer is kept in the jar and taken off it.
//! Cookie values are masked out of the answer's headers and body, so a
//! page that echoes one shows stars. The sandbox's Chrome holds none.
//!
//! A WebSocket to one of the sites is set up the same way, its frames then
//! passed as they are.

use crate::cookie_jar::{Jar, Sent};
use crate::scrub::{Scrub, mask};
use http_body_util::BodyExt;
use http_body_util::combinators::UnsyncBoxBody;
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderValue};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

type Out = UnsyncBoxBody<Bytes, Box<dyn std::error::Error + Send + Sync>>;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// The key every certificate this proxy makes is made with. One per
/// machine, kept 0600 in dined's data directory; a sandbox never has it.
pub struct ProxyKey {
    pkcs8: Vec<u8>,
    spki_sha256: String,
}

impl ProxyKey {
    pub fn load_or_make(sealed: &crate::state::Sealed, path: &Path) -> anyhow::Result<ProxyKey> {
        // Sealed; one another key sealed is made again: Chromes started
        // after trust the new one.
        let pkcs8 =
            sealed.read_or_remake(path, || Ok(rcgen::KeyPair::generate()?.serialize_der()))?;
        let pair = rcgen::KeyPair::try_from(pkcs8.as_slice())?;
        use sha2::Digest;
        let spki_sha256 = data_encoding::BASE64.encode(&sha2::Sha256::digest(
            rcgen::PublicKeyData::subject_public_key_info(&pair),
        ));
        Ok(ProxyKey { pkcs8, spki_sha256 })
    }

    fn pair(&self) -> rcgen::KeyPair {
        rcgen::KeyPair::try_from(self.pkcs8.as_slice()).expect("a key it read before")
    }
}

/// One Chrome's proxy: its profile's jar, and the certificates made so far.
pub struct CookieProxy {
    jar: Arc<Jar>,
    key: ProxyKey,
    certs: Mutex<HashMap<String, Arc<rustls::ServerConfig>>>,
    upstream: Arc<rustls::ClientConfig>,
    /// The sandbox's network: a site it blocks is never proxied, so
    /// Chrome's request goes the sandbox's own way and is blocked there.
    network: Mutex<dine_proto::Network>,
    /// Where each request it passes on is written down (the network audit log).
    log: Mutex<Option<crate::api_guard::CallSink>>,
}

fn unix_now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn text(status: StatusCode, body: &str) -> Response<Out> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(
            http_body_util::Full::new(Bytes::from(body.to_owned()))
                .map_err(|e| match e {})
                .boxed_unsync(),
        )
        .expect("a valid response")
}

/// Headers that belong to one hop, never passed on.
const HOP: &[&str] = &[
    "connection",
    "proxy-connection",
    "keep-alive",
    "te",
    "trailer",
    "transfer-encoding",
    "proxy-authorization",
    "proxy-authenticate",
];

impl CookieProxy {
    /// A proxy for `jar`'s sites. `extra_roots` are trusted beside the
    /// public roots (tests only).
    pub fn new(jar: Arc<Jar>, key: ProxyKey, extra_roots: Vec<CertificateDer<'static>>) -> Self {
        let mut roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        for r in extra_roots {
            let _ = roots.add(r);
        }
        let mut upstream = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
        upstream.alpn_protocols = vec![b"http/1.1".to_vec()];
        CookieProxy {
            jar,
            key,
            certs: Mutex::default(),
            upstream: Arc::new(upstream),
            network: Mutex::default(),
            log: Mutex::default(),
        }
    }

    /// The sandbox's network as it is now.
    pub fn set_network(&self, n: dine_proto::Network) {
        *self.network.lock().unwrap() = n;
    }

    /// The profile's sites the sandbox's network lets it reach.
    fn sites(&self) -> Vec<String> {
        let mut all = self.jar.sites();
        let blocked = dine_proto::browser::blocked_sites(&all, &self.network.lock().unwrap());
        all.retain(|s| !blocked.contains(s));
        all
    }

    pub fn jar(&self) -> &Arc<Jar> {
        &self.jar
    }

    /// The flags that send a Chrome's requests to the profile's sites
    /// through this proxy, served on the guest's loopback `port`.
    pub fn chrome_flags(&self, port: u16) -> Vec<String> {
        vec![
            format!("--proxy-pac-url=http://127.0.0.1:{port}/proxy.pac"),
            format!(
                "--ignore-certificate-errors-spki-list={}",
                self.key.spki_sha256
            ),
        ]
    }

    fn routes(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let net = self.network.lock().unwrap().clone();
        if !dine_proto::browser::blocked_sites(std::slice::from_ref(&host), &net).is_empty() {
            return false;
        }
        self.sites().iter().any(|s| {
            host == *s
                || host
                    .strip_suffix(s.as_str())
                    .is_some_and(|h| h.ends_with('.'))
        })
    }

    /// The PAC file: the profile's sites through `port`, the rest direct.
    fn pac(&self, port: &str) -> String {
        let sites = serde_json::to_string(&self.sites()).expect("strings");
        format!(
            "function FindProxyForURL(url, host) {{\n  host = host.toLowerCase();\n  var sites = {sites};\n  for (var i = 0; i < sites.length; i++) {{\n    if (host == sites[i] || dnsDomainIs(host, '.' + sites[i])) return 'PROXY 127.0.0.1:{port}';\n  }}\n  return 'DIRECT';\n}}\n"
        )
    }

    /// Serves one connection from the sandbox's Chrome.
    pub async fn serve<IO>(self: Arc<Self>, io: IO)
    where
        IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let me = self.clone();
        let svc = hyper::service::service_fn(move |req| {
            let me = me.clone();
            async move { Ok::<_, std::convert::Infallible>(me.front(req).await) }
        });
        let _ = hyper::server::conn::http1::Builder::new()
            .serve_connection(TokioIo::new(io), svc)
            .with_upgrades()
            .await;
    }

    /// What Chrome asks of the proxy itself: the PAC file, a tunnel to a
    /// site (`CONNECT`), or a plain-HTTP request to one.
    async fn front(self: Arc<Self>, req: Request<Incoming>) -> Response<Out> {
        if req.method() == Method::CONNECT {
            let Some(auth) = req.uri().authority().cloned() else {
                return text(StatusCode::BAD_REQUEST, "CONNECT names no host");
            };
            let (host, port) = (auth.host().to_owned(), auth.port_u16().unwrap_or(443));
            if !self.routes(&host) {
                return text(StatusCode::FORBIDDEN, "not a site of this Chrome profile");
            }
            let me = self.clone();
            tokio::spawn(async move {
                match hyper::upgrade::on(req).await {
                    Ok(up) => me.tunnel(TokioIo::new(up), host, port).await,
                    Err(e) => tracing::debug!("a cookie proxy tunnel: {e}"),
                }
            });
            return Response::new(
                http_body_util::Empty::new()
                    .map_err(|e| match e {})
                    .boxed_unsync(),
            );
        }
        if req.uri().authority().is_none() {
            if req.uri().path() == "/proxy.pac" {
                let port = req
                    .headers()
                    .get(header::HOST)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|h| h.rsplit_once(':'))
                    .map(|(_, p)| p.to_owned())
                    .unwrap_or_default();
                let mut r = text(StatusCode::OK, &self.pac(&port));
                r.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/x-ns-proxy-autoconfig"),
                );
                return r;
            }
            return text(StatusCode::NOT_FOUND, "dine's cookie proxy");
        }
        let (host, port) = match req.uri().authority() {
            Some(a) => (a.host().to_owned(), a.port_u16().unwrap_or(80)),
            None => unreachable!("checked above"),
        };
        if req.uri().scheme_str() != Some("http") || !self.routes(&host) {
            return text(StatusCode::FORBIDDEN, "not a site of this Chrome profile");
        }
        self.forward(req, false, host, port).await
    }

    /// The TLS server config for `host`: a certificate made for it with
    /// the proxy's key.
    fn server_config(&self, host: &str) -> anyhow::Result<Arc<rustls::ServerConfig>> {
        if let Some(c) = self.certs.lock().unwrap().get(host) {
            return Ok(c.clone());
        }
        let pair = self.key.pair();
        let mut p = rcgen::CertificateParams::default();
        p.subject_alt_names = vec![match host.parse::<std::net::IpAddr>() {
            Ok(ip) => rcgen::SanType::IpAddress(ip),
            Err(_) => rcgen::SanType::DnsName(host.try_into()?),
        }];
        p.not_before = rcgen::date_time_ymd(2026, 1, 1);
        p.not_after = rcgen::date_time_ymd(2036, 1, 1);
        let cert = p.self_signed(&pair)?;
        let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            PrivateKeyDer::Pkcs8(self.key.pkcs8.clone().into()),
        )?;
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        let cfg = Arc::new(cfg);
        let mut all = self.certs.lock().unwrap();
        if all.len() > 256 {
            all.clear();
        }
        all.insert(host.to_owned(), cfg.clone());
        Ok(cfg)
    }

    /// One tunnel Chrome opened to `host`: its TLS ended here, each request
    /// then passed on with the profile's cookies.
    async fn tunnel<IO>(self: Arc<Self>, io: IO, host: String, port: u16)
    where
        IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let cfg = match self.server_config(&host) {
            Ok(c) => c,
            Err(e) => return tracing::warn!("a certificate for {host}: {e:#}"),
        };
        let tls = match tokio_rustls::TlsAcceptor::from(cfg).accept(io).await {
            Ok(t) => t,
            Err(e) => return tracing::debug!("Chrome's TLS to the cookie proxy for {host}: {e}"),
        };
        let me = self.clone();
        let svc = hyper::service::service_fn(move |req| {
            let (me, host) = (me.clone(), host.clone());
            async move { Ok::<_, std::convert::Infallible>(me.forward(req, true, host, port).await) }
        });
        let _ = hyper::server::conn::http1::Builder::new()
            .serve_connection(TokioIo::new(tls), svc)
            .with_upgrades()
            .await;
    }

    async fn forward(
        self: Arc<Self>,
        req: Request<Incoming>,
        https: bool,
        host: String,
        port: u16,
    ) -> Response<Out> {
        let start = std::time::Instant::now();
        let method = req.method().to_string();
        let path = dine_proto::netaudit::redact_path(
            req.uri().path_and_query().map_or("/", |p| p.as_str()),
        );
        let r = match self.pass_on(req, https, &host, port).await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("the cookie proxy to {host}: {e:#}");
                text(
                    StatusCode::BAD_GATEWAY,
                    &format!("dine could not reach {host}: {e:#}"),
                )
            }
        };
        let log = self.log.lock().unwrap().clone();
        if let Some(log) = log {
            log(crate::api_guard::Call {
                host: host.clone(),
                method,
                path,
                status: r.status().as_u16(),
                refused: None,
                credential: None,
                dur_ms: start.elapsed().as_millis() as u64,
            });
        }
        r
    }

    /// Where each request it passes on is written down from now on.
    pub fn set_log(&self, log: impl Fn(crate::api_guard::Call) + Send + Sync + 'static) {
        *self.log.lock().unwrap() = Some(Arc::new(log));
    }

    async fn pass_on(
        &self,
        mut req: Request<Incoming>,
        https: bool,
        host: &str,
        port: u16,
    ) -> anyhow::Result<Response<Out>> {
        let now = unix_now();
        let path_query = req
            .uri()
            .path_and_query()
            .map_or("/".to_owned(), |p| p.as_str().to_owned());
        let path = req.uri().path().to_owned();
        let h = req.headers();
        let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).map(str::to_owned);
        let sent = Sent {
            https,
            site: get("sec-fetch-site"),
            mode: get("sec-fetch-mode"),
            safe: matches!(
                *req.method(),
                Method::GET | Method::HEAD | Method::OPTIONS | Method::TRACE
            ),
        };
        // The guest's own cookies (set by a page's script), then the
        // jar's, which win over one of the same name.
        let jar = self.jar.for_request(host, &path, &sent, now);
        let mut pairs: Vec<(String, String)> = h
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|p| p.split_once('='))
            .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
            .filter(|(n, _)| !jar.iter().any(|(j, _)| j == n))
            .collect();
        pairs.extend(jar);
        let websocket = h
            .get(header::UPGRADE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
        // Chrome's side of a WebSocket, taken over once the site agrees.
        let ours = websocket.then(|| hyper::upgrade::on(&mut req));
        let headers = req.headers_mut();
        for n in HOP {
            headers.remove(*n);
        }
        if !websocket {
            headers.remove(header::UPGRADE);
        } else {
            headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
        }
        headers.remove(header::COOKIE);
        if !pairs.is_empty() {
            let line: Vec<String> = pairs.iter().map(|(n, v)| format!("{n}={v}")).collect();
            headers.insert(header::COOKIE, HeaderValue::from_str(&line.join("; "))?);
        }
        // Plain bodies, so cookie values can be masked out of them.
        headers.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_static("identity"),
        );
        let default_port = if https { 443 } else { 80 };
        let authority = match port == default_port {
            true => host.to_owned(),
            false => format!("{host}:{port}"),
        };
        headers.insert(header::HOST, HeaderValue::from_str(&authority)?);
        *req.uri_mut() = path_query.parse()?;

        let tcp = tokio::time::timeout(
            CONNECT_TIMEOUT,
            tokio::net::TcpStream::connect((host, port)),
        )
        .await
        .map_err(|_| anyhow::anyhow!("connecting timed out"))??;
        let mut send = match https {
            true => {
                let name = ServerName::try_from(host.to_owned())?;
                let tls = tokio::time::timeout(
                    CONNECT_TIMEOUT,
                    tokio_rustls::TlsConnector::from(self.upstream.clone()).connect(name, tcp),
                )
                .await
                .map_err(|_| anyhow::anyhow!("the TLS handshake timed out"))??;
                let (send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls)).await?;
                tokio::spawn(async move {
                    let _ = conn.with_upgrades().await;
                });
                send
            }
            false => {
                let (send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tcp)).await?;
                tokio::spawn(async move {
                    let _ = conn.with_upgrades().await;
                });
                send
            }
        };
        let mut resp = send.send_request(req).await?;
        let theirs = (resp.status() == StatusCode::SWITCHING_PROTOCOLS)
            .then(|| hyper::upgrade::on(&mut resp));
        let (mut parts, body) = resp.into_parts();
        for v in parts.headers.get_all(header::SET_COOKIE) {
            if let Ok(v) = v.to_str() {
                self.jar.set_cookie(host, &path, v, now);
            }
        }
        parts.headers.remove(header::SET_COOKIE);
        for n in HOP {
            parts.headers.remove(*n);
        }
        let secrets = Arc::new(self.jar.secrets());
        for v in parts.headers.values_mut() {
            let mut b = v.as_bytes().to_vec();
            if mask(&mut b, &secrets) {
                *v = HeaderValue::from_bytes(&b)?;
            }
        }
        if let Some(theirs) = theirs {
            parts
                .headers
                .insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
            drop(body);
            if let Some(ours) = ours {
                tokio::spawn(async move {
                    if let (Ok(a), Ok(b)) = (theirs.await, ours.await) {
                        let (mut a, mut b) = (TokioIo::new(a), TokioIo::new(b));
                        let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
                    }
                });
            }
            return Ok(Response::from_parts(
                parts,
                http_body_util::Empty::new()
                    .map_err(|e| match e {})
                    .boxed_unsync(),
            ));
        }
        let keep = secrets.iter().map(Vec::len).max().unwrap_or(1) - 1;
        Ok(Response::from_parts(
            parts,
            Scrub::new(body, secrets, keep, None, "").boxed_unsync(),
        ))
    }
}
