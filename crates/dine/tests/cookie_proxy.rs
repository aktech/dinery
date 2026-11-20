//! dine's cookie proxy with a real Chrome, run as a sandbox runs it: the
//! profile's cookies stay on the host, are added to each request to their
//! site, and what the site sets is kept there too. Chrome's own cookie
//! database never holds a value of them, and no page shows one.

use crate::common;
use dine::cookie_jar::{Cookie, Jar, SameSite};
use dine::cookie_proxy::{CookieProxy, ProxyKey};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

const SID: &str = "real-session-secret-0123456789";
const FRESH: &str = "rotated-session-secret-abcdef";

/// What the site was sent, in order: each request's Cookie header.
type Seen = Arc<Mutex<Vec<String>>>;

/// An HTTPS site on localhost: `/rotate` sets a new session cookie; every
/// page shows the cookies it got, as a careless site might.
/// This computer's address on its network: Chrome never sends loopback
/// through a proxy, so the test site is reached at this one.
fn my_address() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

async fn site(ip: std::net::IpAddr) -> (u16, rustls::pki_types::CertificateDer<'static>, Seen) {
    let key = rcgen::KeyPair::generate().unwrap();
    let mut params = rcgen::CertificateParams::default();
    params.subject_alt_names = vec![rcgen::SanType::IpAddress(ip)];
    let cert = params.self_signed(&key).unwrap();
    let der = cert.der().clone();
    let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![der.clone()],
        rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = tokio::net::TcpListener::bind((ip, 0)).await.unwrap();
    let port = l.local_addr().unwrap().port();
    let seen: Seen = Arc::default();
    let s2 = seen.clone();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = l.accept().await.unwrap();
            let (acceptor, seen) = (acceptor.clone(), s2.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let svc = hyper::service::service_fn(move |req: hyper::Request<_>| {
                    let seen = seen.clone();
                    async move {
                        let cookie = req
                            .headers()
                            .get("cookie")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned();
                        seen.lock().unwrap().push(cookie.clone());
                        let mut r = hyper::Response::builder().header("content-type", "text/html");
                        if req.uri().path() == "/rotate" {
                            r = r.header(
                                "set-cookie",
                                format!("sid={FRESH}; Path=/; Secure; HttpOnly; Max-Age=3600"),
                            );
                        }
                        Ok::<_, std::convert::Infallible>(
                            r.body(http_body_util::Full::new(hyper::body::Bytes::from(
                                format!("<p>cookies=[{cookie}]</p>"),
                            )))
                            .unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tls), svc)
                    .await;
            });
        }
    });
    (port, der, seen)
}

fn chromium() -> Option<&'static str> {
    ["chromium", "chromium-browser", "google-chrome"]
        .into_iter()
        .find(|c| {
            Command::new(c)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        })
}

/// What a page shows in Chrome on `dir`, with the flags a sandbox's Chrome
/// on a profile gets.
fn browse(chrome: &str, dir: &Path, flags: &[String], url: &str) -> String {
    let out = Command::new(chrome)
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
            "--password-store=basic",
        ])
        .args(flags)
        .arg(format!("--user-data-dir={}", dir.display()))
        .args(["--dump-dom", url])
        .output()
        .unwrap();
    if std::env::var_os("DINE_TEST_CHROME_LOG").is_some() {
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[tokio::test]
async fn chrome_is_signed_in_through_the_proxy_and_never_holds_a_cookie_value() {
    let Some(chrome) = chromium() else {
        eprintln!("SKIPPED: no Chromium on this computer");
        return;
    };
    let Some(ip) = my_address() else {
        eprintln!("SKIPPED: this computer has no address but loopback");
        return;
    };
    let (site_port, site_cert, seen) = site(ip).await;
    let jar = Arc::new(Jar::new(vec![Cookie {
        host: ip.to_string(),
        name: "sid".into(),
        value: SID.into(),
        path: "/".into(),
        secure: true,
        http_only: true,
        expires: None,
        same_site: SameSite::Lax,
    }]));
    let dir = std::env::temp_dir().join(format!("dine-cookie-proxy-{}", common::unique()));
    std::fs::create_dir_all(&dir).unwrap();
    let key = ProxyKey::load_or_make(&common::sealed_in(&dir), &dir.join("key")).unwrap();
    let proxy = Arc::new(CookieProxy::new(jar.clone(), key, vec![site_cert]));
    // Each request it passes on is written down, with no cookie value.
    let calls: Arc<std::sync::Mutex<Vec<dine::api_guard::Call>>> = Arc::default();
    let into = calls.clone();
    proxy.set_log(move |c| into.lock().unwrap().push(c));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = l.local_addr().unwrap().port();
    let p = proxy.clone();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = l.accept().await.unwrap();
            tokio::spawn(p.clone().serve(tcp));
        }
    });
    let profile = dir.join("chrome");
    let flags = proxy.chrome_flags(proxy_port);
    let url = |p: &str| format!("https://{ip}:{site_port}{p}");

    let page = tokio::task::spawn_blocking({
        let (profile, flags, u) = (profile.clone(), flags.clone(), url("/"));
        move || browse(chrome, &profile, &flags, &u)
    })
    .await
    .unwrap();
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .any(|c| c.contains(&format!("sid={SID}"))),
        "the site did not get the profile's cookie: {:?}\n{page}",
        seen.lock().unwrap()
    );
    assert!(!page.contains(SID), "the page showed the cookie: {page}");
    assert!(page.contains("sid=*****"), "{page}");

    // The site rotates the session: the new value is kept on the host.
    tokio::task::spawn_blocking({
        let (profile, flags, u) = (profile.clone(), flags.clone(), url("/rotate"));
        move || browse(chrome, &profile, &flags, &u)
    })
    .await
    .unwrap();
    tokio::task::spawn_blocking({
        let (profile, flags, u) = (profile.clone(), flags.clone(), url("/"));
        move || browse(chrome, &profile, &flags, &u)
    })
    .await
    .unwrap();
    assert!(
        seen.lock()
            .unwrap()
            .last()
            .unwrap()
            .contains(&format!("sid={FRESH}")),
        "{:?}",
        seen.lock().unwrap()
    );
    assert!(jar.all().iter().any(|c| c.value == FRESH));
    let calls = calls.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|c| c.host == ip.to_string() && c.path == "/rotate"),
        "{calls:?}"
    );
    let written = format!("{calls:?}");
    assert!(
        !written.contains(SID) && !written.contains(FRESH),
        "{written}"
    );

    // Chrome's own cookie database holds neither value.
    let held = dine::chrome_profile::Archive::from_dir(&profile)
        .map(|a| a.cookies().unwrap())
        .unwrap_or_default();
    assert!(
        held.iter().all(|c| c.value != SID && c.value != FRESH),
        "{held:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The sandbox's network still decides: a profile site its network does
/// not let it reach is not proxied (Chrome goes the sandbox's own way,
/// where it is blocked), nor tunnelled to if asked.
#[tokio::test]
async fn a_site_the_sandboxs_network_blocks_is_never_proxied() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let c = |host: &str| Cookie {
        host: host.into(),
        name: "sid".into(),
        value: SID.into(),
        path: "/".into(),
        secure: true,
        http_only: true,
        expires: None,
        same_site: SameSite::Lax,
    };
    let jar = Arc::new(Jar::new(vec![c(".github.com"), c(".mail.example.com")]));
    let dir = std::env::temp_dir().join(format!("dine-cookie-proxy-{}", common::unique()));
    std::fs::create_dir_all(&dir).unwrap();
    let proxy = Arc::new(CookieProxy::new(
        jar,
        ProxyKey::load_or_make(&common::sealed_in(&dir), &dir.join("key")).unwrap(),
        vec![],
    ));
    proxy.set_network(dine_proto::Network {
        allowlist: false,
        allow: vec![],
        deny: vec!["*.example.com".into()],
    });
    let ask = |req: String| {
        let proxy = proxy.clone();
        async move {
            let (mut a, b) = tokio::io::duplex(64 * 1024);
            tokio::spawn(proxy.serve(b));
            a.write_all(req.as_bytes()).await.unwrap();
            let mut out = vec![0u8; 8192];
            let n = a.read(&mut out).await.unwrap();
            String::from_utf8_lossy(&out[..n]).into_owned()
        }
    };
    let pac = ask("GET /proxy.pac HTTP/1.1\r\nhost: 127.0.0.1:7485\r\n\r\n".into()).await;
    assert!(
        pac.contains("\"github.com\"") && !pac.contains("mail"),
        "{pac}"
    );
    let tunnel =
        ask("CONNECT mail.example.com:443 HTTP/1.1\r\nhost: mail.example.com:443\r\n\r\n".into())
            .await;
    assert!(tunnel.starts_with("HTTP/1.1 403"), "{tunnel}");
    let _ = std::fs::remove_dir_all(&dir);
}
