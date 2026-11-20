//! Azure through dined: a service principal's token is minted on the host
//! against a fake Entra token endpoint (TLS, its own CA), and the
//! sandbox's managed-identity endpoint (the App Service protocol) answers
//! only placeholders, one per resource, behind the identity header, for
//! granted resources only, logging every request.
use crate::kube;

use dine::azure::{self, ClientAuth, Endpoint, Grant, ServicePrincipal};
use dine::oauth::RefreshError;
use dine_proto::audit::Entry;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use kube::Pki;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const TENANT: &str = "00000000-0000-0000-0000-000000000000";
const CLIENT: &str = "11111111-1111-1111-1111-111111111111";
const OTHER_CLIENT: &str = "22222222-2222-2222-2222-222222222222";
const SECRET: &str = "test-client-secret-not-real";
const HEADER: &str = "dine-identity-header-for-test";
const KEY: &[u8] = b"a key only dined has, for the tests";

/// Each token request: its path and form.
type Forms = Arc<Mutex<Vec<(String, HashMap<String, String>)>>>;

/// A fake Entra token endpoint: takes only `SECRET` for `CLIENT` and
/// records each form it is sent.
async fn fake_entra(pki: &Pki) -> (String, Forms) {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(pki.server_cert_pem.as_bytes()).unwrap()],
            PrivateKeyDer::from_pem_slice(pki.server_key_pem.as_bytes()).unwrap(),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("https://{}", l.local_addr().unwrap());
    let seen: Forms = Arc::default();
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (acceptor, seen) = (acceptor.clone(), s.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(c).await else {
                    return;
                };
                let svc = hyper::service::service_fn(move |req: Request<Incoming>| {
                    let seen = seen.clone();
                    async move {
                        let path = req.uri().path().to_owned();
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let form: HashMap<String, String> = form_urlencoded::parse(&body)
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                        seen.lock().unwrap().push((path, form.clone()));
                        let ok = form.get("client_id").map(String::as_str) == Some(CLIENT)
                            && form.get("client_secret").map(String::as_str) == Some(SECRET);
                        let (status, json) = match ok {
                            true => (
                                200,
                                r#"{"token_type":"Bearer","expires_in":3599,"ext_expires_in":3599,"access_token":"real-azure-token-0123456789"}"#,
                            ),
                            false => (
                                401,
                                r#"{"error":"invalid_client","error_description":"AADSTS7000215: Invalid client secret provided."}"#,
                            ),
                        };
                        Ok::<_, std::convert::Infallible>(
                            Response::builder()
                                .status(status)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from_static(json.as_bytes())))
                                .unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(tls), svc)
                    .await;
            });
        }
    });
    (addr, seen)
}

/// A client that trusts only the test CA.
fn http(pki: &Pki) -> reqwest::Client {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(pki.ca_pem.as_bytes()).unwrap())
        .unwrap();
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(cfg)
        .build()
        .unwrap()
}

fn sp(authority: &str, secret: &str) -> ServicePrincipal {
    ServicePrincipal {
        authority: authority.into(),
        tenant: TENANT.into(),
        client_id: CLIENT.into(),
        auth: ClientAuth::Secret(secret.into()),
    }
}

#[tokio::test]
async fn minting_sends_the_client_credentials_for_the_resource_scope() {
    let pki = Pki::new();
    let (authority, seen) = fake_entra(&pki).await;
    let arm = azure::resource("https://management.core.windows.net/").unwrap();
    let fresh = azure::mint(&http(&pki), &sp(&authority, SECRET), arm, 1_000)
        .await
        .unwrap();
    assert_eq!(fresh.access_token, "real-azure-token-0123456789");
    assert_eq!(fresh.expires, 1_000 + 3599);
    let first = seen.lock().unwrap()[0].clone();
    let (path, form) = &first;
    assert_eq!(path, &format!("/{TENANT}/oauth2/v2.0/token"));
    assert_eq!(form["grant_type"], "client_credentials");
    assert_eq!(form["client_id"], CLIENT);
    assert_eq!(form["client_secret"], SECRET);
    assert_eq!(form["scope"], "https://management.azure.com/.default");

    let storage = azure::resource("https://storage.azure.com/.default").unwrap();
    azure::mint(&http(&pki), &sp(&authority, SECRET), storage, 0)
        .await
        .unwrap();
    assert_eq!(
        seen.lock().unwrap()[1].1["scope"],
        "https://storage.azure.com/.default"
    );
}

#[tokio::test]
async fn a_wrong_client_secret_is_refused_and_not_retried_blindly() {
    let pki = Pki::new();
    let (authority, _) = fake_entra(&pki).await;
    let arm = azure::resource("https://management.azure.com").unwrap();
    let err = azure::mint(&http(&pki), &sp(&authority, "wrong"), arm, 0)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, RefreshError::Refused(why) if why.contains("invalid_client")),
        "{err}"
    );
    assert!(!err.to_string().contains("wrong"));
}

#[test]
fn a_tenant_that_could_change_the_token_url_is_refused() {
    let mut p = sp("https://login.example.com", SECRET);
    p.tenant = "../evil".into();
    assert!(p.token_url().is_err());
    p.tenant = TENANT.into();
    assert_eq!(
        p.token_url().unwrap(),
        format!("https://login.example.com/{TENANT}/oauth2/v2.0/token")
    );
}

#[test]
fn a_token_is_refreshed_ten_minutes_before_it_expires() {
    let expires = 10_000;
    assert!(!azure::due(expires, expires - 601));
    assert!(azure::due(expires, expires - 600));
    assert!(azure::due(expires, expires + 5));
    assert!(azure::due(0, 1), "no token yet");
}

#[test]
fn resources_are_found_however_a_client_spells_them() {
    let arm = azure::resource("https://management.azure.com/").unwrap();
    assert_eq!(arm.hosts, ["management.azure.com"]);
    for spelling in [
        "https://management.core.windows.net/",
        "https://management.azure.com",
        "https://management.azure.com//.default",
        "HTTPS://Management.Azure.com/.default",
    ] {
        assert_eq!(
            azure::resource(spelling).unwrap().key,
            arm.key,
            "{spelling}"
        );
    }
    assert_eq!(
        azure::resource("https://vault.azure.net").unwrap().hosts,
        ["*.vault.azure.net"]
    );
    let storage = azure::resource("https://storage.azure.com/").unwrap();
    assert!(storage.hosts.contains(&"*.blob.core.windows.net"));
    assert!(storage.hosts.contains(&"*.dfs.core.windows.net"));
    assert_eq!(
        azure::resource("https://graph.microsoft.com/")
            .unwrap()
            .hosts,
        ["graph.microsoft.com"]
    );
    // The AKS server app (kubelogin) and anything unknown: not served.
    assert!(azure::resource("6dae42f8-4368-4678-94ff-3960e28e3630").is_none());
    assert!(azure::resource("https://example.com").is_none());
}

fn grant(client: &str, credential: &str, resources: &[&str]) -> Grant {
    Grant::new(KEY, "sb-1", credential, TENANT, client, resources).unwrap()
}

#[test]
fn a_grant_has_one_distinct_placeholder_per_resource_and_sandbox() {
    let g = grant(CLIENT, "azure-dev", &["arm", "graph", "storage"]);
    let p: Vec<&str> = g.tokens.iter().map(|t| t.placeholder.as_str()).collect();
    assert_eq!(p.len(), 3);
    assert!(p[0] != p[1] && p[1] != p[2] && p[0] != p[2]);
    // msb takes a custom placeholder of at most 1024 bytes, one line.
    assert!(
        p.iter()
            .all(|x| x.len() <= 1024 && !x.contains(['\n', '\r', '\0']))
    );
    let again = grant(CLIENT, "azure-dev", &["arm"]);
    assert_eq!(again.tokens[0].placeholder, p[0], "stable across restarts");
    let other = Grant::new(KEY, "sb-2", "azure-dev", TENANT, CLIENT, &["arm"]).unwrap();
    assert_ne!(other.tokens[0].placeholder, p[0]);
    assert!(Grant::new(KEY, "sb-1", "azure-dev", TENANT, CLIENT, &["nope"]).is_err());
}

/// The endpoint for one sandbox, on a loopback port, logging every use.
async fn endpoint(grants: Vec<Grant>) -> (String, Arc<Mutex<Vec<Entry>>>) {
    // reqwest, built without a crypto provider, needs one for its clients.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let log: Arc<Mutex<Vec<Entry>>> = Arc::default();
    let l2 = log.clone();
    let e = Arc::new(Endpoint::new(
        HEADER.into(),
        Box::new(move |x| l2.lock().unwrap().push(x)),
    ));
    e.set(grants);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let e = e.clone();
            tokio::spawn(async move { e.serve(c).await });
        }
    });
    (addr, log)
}

/// Asks the way MSAL and azure-identity do on App Service.
async fn ask(base: &str, header: Option<&str>, query: &[(&str, &str)]) -> (u16, serde_json::Value) {
    let mut q = vec![("api-version", "2019-08-01")];
    q.extend_from_slice(query);
    let q: String = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(q)
        .finish();
    let mut r = reqwest::Client::new()
        .get(format!("{base}{}?{q}", azure::PATH))
        .header("Metadata", "true");
    if let Some(h) = header {
        r = r.header("X-IDENTITY-HEADER", h);
    }
    let r = r.send().await.unwrap();
    let status = r.status().as_u16();
    let text = r.text().await.unwrap();
    (status, serde_json::from_str(&text).unwrap_or_default())
}

fn jwt_payload(token: &str) -> serde_json::Value {
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "a JWT has three parts: {token}");
    let raw = data_encoding::BASE64URL_NOPAD
        .decode(parts[1].as_bytes())
        .unwrap();
    serde_json::from_slice(&raw).unwrap()
}

#[tokio::test]
async fn the_endpoint_answers_the_placeholder_for_the_resource_asked() {
    let g = grant(CLIENT, "azure-dev", &["arm", "storage"]);
    let arm = g.tokens[0].placeholder.clone();
    let storage = g.tokens[1].placeholder.clone();
    let (base, log) = endpoint(vec![g]).await;
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let (status, body) = ask(
        &base,
        Some(HEADER),
        &[("resource", "https://management.core.windows.net/")],
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["access_token"], arm.as_str());
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["resource"], "https://management.core.windows.net/");
    assert_eq!(body["client_id"], CLIENT);
    let expires: u64 = body["expires_on"].as_str().unwrap().parse().unwrap();
    assert!(expires > before + 600);
    // az login --identity reads the tenant from the token, unverified.
    assert_eq!(jwt_payload(&arm)["tid"], TENANT);

    let (status, body) = ask(
        &base,
        Some(HEADER),
        &[("resource", "https://storage.azure.com")],
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body["access_token"], storage.as_str());

    let log = log.lock().unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].service, "azure");
    assert_eq!(log[0].action, "token");
    assert_eq!(log[0].credential, "azure-dev");
    assert_eq!(log[0].resource, "https://management.core.windows.net/");
    assert_eq!(log[0].status, Some(200));
    assert_eq!(log[0].refused, None);
}

#[tokio::test]
async fn a_missing_or_wrong_identity_header_is_refused() {
    let (base, log) = endpoint(vec![grant(CLIENT, "azure-dev", &["arm"])]).await;
    let q = [("resource", "https://management.azure.com/")];
    let (status, body) = ask(&base, None, &q).await;
    assert_eq!(status, 401);
    assert!(body.get("access_token").is_none());
    let (status, body) = ask(&base, Some("dine-identity-header-for-tesT"), &q).await;
    assert_eq!(status, 401);
    assert!(body.get("access_token").is_none());
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 2);
    assert!(
        log.iter()
            .all(|e| e.refused.is_some() && e.status == Some(401))
    );
}

#[tokio::test]
async fn resources_unknown_or_not_granted_are_refused() {
    let (base, log) = endpoint(vec![grant(CLIENT, "azure-dev", &["arm"])]).await;
    let (status, body) = ask(&base, Some(HEADER), &[("resource", "https://example.com")]).await;
    assert_eq!(status, 400);
    assert!(body.get("access_token").is_none());
    let (status, body) = ask(
        &base,
        Some(HEADER),
        &[("resource", "https://vault.azure.net")],
    )
    .await;
    assert_eq!(status, 403);
    assert!(body.get("access_token").is_none());
    assert!(body["message"].as_str().unwrap().contains("vault"));
    let (status, _) = ask(&base, Some(HEADER), &[]).await;
    assert_eq!(status, 400);
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 3);
    assert_eq!(log[1].resource, "https://vault.azure.net");
    assert!(log.iter().all(|e| e.refused.is_some()));
}

#[tokio::test]
async fn a_client_id_picks_the_grant_and_the_first_is_the_default() {
    let first = grant(CLIENT, "azure-dev", &["arm"]);
    let second = grant(OTHER_CLIENT, "azure-prod", &["arm"]);
    let (p1, p2) = (
        first.tokens[0].placeholder.clone(),
        second.tokens[0].placeholder.clone(),
    );
    let (base, log) = endpoint(vec![first, second]).await;
    let r = ("resource", "https://management.azure.com/");
    let (_, body) = ask(&base, Some(HEADER), &[r]).await;
    assert_eq!(body["access_token"], p1.as_str());
    let (_, body) = ask(&base, Some(HEADER), &[r, ("client_id", OTHER_CLIENT)]).await;
    assert_eq!(body["access_token"], p2.as_str());
    let (status, _) = ask(
        &base,
        Some(HEADER),
        &[r, ("client_id", "33333333-3333-3333-3333-333333333333")],
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(log.lock().unwrap()[1].credential, "azure-prod");
}

#[tokio::test]
async fn with_nothing_granted_nothing_is_answered() {
    let (base, _) = endpoint(vec![]).await;
    let (status, body) = ask(
        &base,
        Some(HEADER),
        &[("resource", "https://management.azure.com/")],
    )
    .await;
    assert_eq!(status, 404);
    assert!(body.get("access_token").is_none());
}

#[test]
fn the_sandbox_is_pointed_at_the_endpoint_with_its_header() {
    let env = azure::guest_env(HEADER);
    assert_eq!(
        env,
        vec![
            (
                "IDENTITY_ENDPOINT".to_owned(),
                format!(
                    "http://127.0.0.1:{}{}",
                    dine_proto::mux::AZURE_PORT,
                    azure::PATH
                )
            ),
            ("IDENTITY_HEADER".to_owned(), HEADER.to_owned()),
        ]
    );
    let h = azure::identity_header(KEY, "sb-1");
    assert_eq!(h, azure::identity_header(KEY, "sb-1"));
    assert_ne!(h, azure::identity_header(KEY, "sb-2"));
}
