//! A fake Kubernetes API server for the proxy tests: TLS with its own CA,
//! and either a bearer token or a client certificate it accepts. It answers
//! every request with a small JSON body, streams forever when asked
//! (`stream=forever`), echoes bytes after an `Upgrade`, and records what
//! reached it.
#![allow(dead_code)]

use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::convert::Infallible;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A CA, a server certificate for 127.0.0.1 and a client certificate, all
/// made with the openssl command line.
pub struct Pki {
    pub ca_pem: String,
    pub server_cert_pem: String,
    pub server_key_pem: String,
    pub client_cert_pem: String,
    pub client_key_pem: String,
}

fn openssl(dir: &Path, args: &[&str]) {
    let out = Command::new("openssl")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the tests need the openssl command");
    assert!(
        out.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

impl Pki {
    pub fn new() -> Pki {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("dine-kube-pki-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let ec = [
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
        ];
        let mut ca = vec!["req", "-x509", "-days", "2", "-subj", "/CN=test-ca"];
        ca.extend(ec);
        ca.extend(["-keyout", "ca.key", "-out", "ca.pem"]);
        ca.extend(["-addext", "basicConstraints=critical,CA:TRUE"]);
        ca.extend(["-addext", "keyUsage=critical,keyCertSign"]);
        openssl(&d, &ca);
        for (name, subj, ext) in [
            (
                "server",
                "/CN=kube-apiserver",
                "subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=CA:FALSE",
            ),
            (
                "client",
                "/CN=alice/O=dev",
                "extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE",
            ),
        ] {
            let mut r = vec!["req", "-subj", subj];
            r.extend(ec);
            let (k, c) = (format!("{name}.key"), format!("{name}.csr"));
            r.extend(["-keyout", &k, "-out", &c]);
            openssl(&d, &r);
            let e = format!("{name}.ext");
            std::fs::write(d.join(&e), ext).unwrap();
            let p = format!("{name}.pem");
            openssl(
                &d,
                &[
                    "x509",
                    "-req",
                    "-days",
                    "2",
                    "-in",
                    &c,
                    "-CA",
                    "ca.pem",
                    "-CAkey",
                    "ca.key",
                    "-CAcreateserial",
                    "-extfile",
                    &e,
                    "-out",
                    &p,
                ],
            );
        }
        let read = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        let pki = Pki {
            ca_pem: read("ca.pem"),
            server_cert_pem: read("server.pem"),
            server_key_pem: read("server.key"),
            client_cert_pem: read("client.pem"),
            client_key_pem: read("client.key"),
        };
        let _ = std::fs::remove_dir_all(&d);
        pki
    }
}

/// One request as it reached the fake API server.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub client_cert: bool,
    pub headers: Vec<(String, String)>,
    /// The request's body, as text.
    pub body: String,
}

/// Starts the fake API server. With `token`, it takes only that bearer
/// token; without, only a client certificate from the test CA.
pub async fn fake_api(pki: &Pki, token: Option<&str>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(pki.ca_pem.as_bytes()).unwrap())
        .unwrap();
    let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
        Arc::new(roots),
        provider.clone(),
    )
    .allow_unauthenticated()
    .build()
    .unwrap();
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_client_cert_verifier(verifier)
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(pki.server_cert_pem.as_bytes()).unwrap()],
            PrivateKeyDer::from_pem_slice(pki.server_key_pem.as_bytes()).unwrap(),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("https://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let s = seen.clone();
    let token = token.map(|t| format!("Bearer {t}"));
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (acceptor, seen, token) = (acceptor.clone(), s.clone(), token.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(c).await else {
                    return;
                };
                let client_cert = tls.get_ref().1.peer_certificates().is_some();
                let svc = hyper::service::service_fn(move |req: Request<Incoming>| {
                    let (seen, token) = (seen.clone(), token.clone());
                    async move { Ok::<_, Infallible>(answer(req, client_cert, &seen, token).await) }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(tls), svc)
                    .with_upgrades()
                    .await;
            });
        }
    });
    (addr, seen)
}

type Body = http_body_util::combinators::BoxBody<Bytes, Infallible>;

fn full(status: u16, s: &str) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(s.to_owned())).boxed())
        .unwrap()
}

async fn answer(
    mut req: Request<Incoming>,
    client_cert: bool,
    seen: &Mutex<Vec<Seen>>,
    token: Option<String>,
) -> Response<Body> {
    let authorization = req
        .headers()
        .get("authorization")
        .map(|v| v.to_str().unwrap().to_owned());
    let ok = match &token {
        Some(t) => authorization.as_ref() == Some(t),
        None => client_cert,
    };
    if !ok {
        return full(401, r#"{"kind":"Status","code":401}"#);
    }
    let path = req
        .uri()
        .path_and_query()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_default();
    let body = match req.headers().contains_key("upgrade") {
        true => String::new(),
        false => req
            .body_mut()
            .collect()
            .await
            .map(|b| String::from_utf8_lossy(&b.to_bytes()).into_owned())
            .unwrap_or_default(),
    };
    seen.lock().unwrap().push(Seen {
        body,
        method: req.method().to_string(),
        path: path.clone(),
        authorization,
        client_cert,
        headers: req
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_owned()))
            .collect(),
    });
    if req.headers().contains_key("upgrade") {
        let on = hyper::upgrade::on(&mut req);
        tokio::spawn(async move {
            let Ok(up) = on.await else { return };
            let mut io = TokioIo::new(up);
            let mut buf = [0u8; 1024];
            while let Ok(n) = io.read(&mut buf).await {
                if n == 0 || io.write_all(&buf[..n]).await.is_err() {
                    return;
                }
            }
        });
        return Response::builder()
            .status(101)
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .body(Full::new(Bytes::new()).boxed())
            .unwrap();
    }
    if path.contains("stream=forever") {
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<Frame<Bytes>, Infallible>>(4);
        tokio::spawn(async move {
            loop {
                let ev = Frame::data(Bytes::from_static(b"{\"type\":\"ADDED\"}\n"));
                if tx.send(Ok(ev)).await.is_err() {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        });
        let stream = futures_util_stream(rx);
        return Response::builder()
            .status(200)
            .body(StreamBody::new(stream).boxed())
            .unwrap();
    }
    full(200, &format!(r#"{{"kind":"Echo","path":{path:?}}}"#))
}

/// An mpsc receiver as a `Stream`, without another dependency.
fn futures_util_stream<T>(
    mut rx: tokio::sync::mpsc::Receiver<T>,
) -> impl futures_core::Stream<Item = T> {
    struct S<T>(tokio::sync::mpsc::Receiver<T>);
    impl<T> futures_core::Stream for S<T> {
        type Item = T;
        fn poll_next(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<T>> {
            self.0.poll_recv(cx)
        }
    }
    let _ = &mut rx;
    S(rx)
}
