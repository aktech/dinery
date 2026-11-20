//! GCP through dine: a service account key stays on the host, where dined
//! mints short-lived access tokens with it; the sandbox talks to a fake
//! metadata server that hands out only a placeholder for the token.

use dine::gcp::{Identity, MetadataServer, ServiceAccountKey};
use dine::oauth::RefreshError;
use dine_proto::audit::Entry;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const NOW: u64 = 1_800_000_000;
const REAL: &str = "ya29.real-access-token-0123456789";
const CLOUD: &str = "https://www.googleapis.com/auth/cloud-platform";
const PLACEHOLDER: &str = "$MSB_DINE_SECRET_0123abcd";
const EMAIL: &str = "builder@demo-project.iam.gserviceaccount.com";

/// An RSA key made with the openssl command: the PKCS#8 PEM a service
/// account key file holds, and the public key as PKCS#1 DER for ring.
struct RsaKey {
    private_pem: String,
    public_der: Vec<u8>,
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

fn rsa_key() -> RsaKey {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("dine-gcp-key-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    openssl(
        &d,
        &[
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
            "-out",
            "key.pem",
        ],
    );
    openssl(
        &d,
        &[
            "rsa",
            "-in",
            "key.pem",
            "-RSAPublicKey_out",
            "-outform",
            "DER",
            "-out",
            "pub.der",
        ],
    );
    let k = RsaKey {
        private_pem: std::fs::read_to_string(d.join("key.pem")).unwrap(),
        public_der: std::fs::read(d.join("pub.der")).unwrap(),
    };
    let _ = std::fs::remove_dir_all(&d);
    k
}

/// A service account key file as the Google Cloud console downloads it.
fn key_json(k: &RsaKey, token_uri: &str) -> String {
    serde_json::json!({
        "type": "service_account",
        "project_id": "demo-project",
        "private_key_id": "0123456789abcdef",
        "private_key": k.private_pem,
        "client_email": EMAIL,
        "client_id": "100000000000000000001",
        "auth_uri": "https://accounts.google.com/o/oauth2/auth",
        "token_uri": token_uri,
    })
    .to_string()
}

fn b64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).unwrap()
}

/// Checks a JWT's RS256 signature with the public key and returns its
/// header and claims.
fn verify(jwt: &str, public_der: &[u8]) -> (serde_json::Value, serde_json::Value) {
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3, "a JWT has three parts");
    let signed = format!("{}.{}", parts[0], parts[1]);
    ring::signature::UnparsedPublicKey::new(
        &ring::signature::RSA_PKCS1_2048_8192_SHA256,
        public_der,
    )
    .verify(signed.as_bytes(), &b64(parts[2]))
    .expect("the JWT's signature verifies with the service account's public key");
    (
        serde_json::from_slice(&b64(parts[0])).unwrap(),
        serde_json::from_slice(&b64(parts[1])).unwrap(),
    )
}

#[test]
fn the_assertion_is_signed_by_the_key_and_names_the_account_scope_and_token_endpoint() {
    let k = rsa_key();
    let key =
        ServiceAccountKey::parse(&key_json(&k, "https://oauth2.googleapis.com/token")).unwrap();
    assert_eq!(key.client_email, EMAIL);
    assert_eq!(key.project_id, "demo-project");

    let scopes = ["https://www.googleapis.com/auth/cloud-platform".to_owned()];
    let jwt = key.assertion(&scopes, NOW).unwrap();
    let (header, claims) = verify(&jwt, &k.public_der);
    assert_eq!(header["alg"], "RS256");
    assert_eq!(header["typ"], "JWT");
    assert_eq!(header["kid"], "0123456789abcdef");
    assert_eq!(claims["iss"], EMAIL);
    assert_eq!(
        claims["scope"],
        "https://www.googleapis.com/auth/cloud-platform"
    );
    assert_eq!(claims["aud"], "https://oauth2.googleapis.com/token");
    assert_eq!(claims["iat"], NOW);
    assert_eq!(claims["exp"], NOW + 3600);
}

/// A fake Google token endpoint on a loopback port: it takes the JWT
/// bearer grant only when the assertion verifies with `public_der`, and
/// records the claims of each one it took.
async fn token_endpoint(public_der: Vec<u8>) -> (String, Arc<Mutex<Vec<serde_json::Value>>>) {
    let seen: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", l.local_addr().unwrap());
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (public_der, s) = (public_der.clone(), s.clone());
            let svc =
                hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let (public_der, s) = (public_der.clone(), s.clone());
                    async move {
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let form: std::collections::HashMap<String, String> =
                            form_urlencoded::parse(&body).into_owned().collect();
                        let ok = form.get("grant_type").map(String::as_str)
                            == Some("urn:ietf:params:oauth:grant-type:jwt-bearer");
                        let (code, answer) = match (ok, form.get("assertion")) {
                            (true, Some(a)) => {
                                let (_, claims) = verify(a, &public_der);
                                s.lock().unwrap().push(claims);
                                (
                                    200,
                                    serde_json::json!({
                                        "access_token": REAL,
                                        "expires_in": 3599,
                                        "token_type": "Bearer",
                                    }),
                                )
                            }
                            _ => (400, serde_json::json!({"error": "invalid_grant"})),
                        };
                        Ok::<_, std::convert::Infallible>(
                            hyper::Response::builder()
                                .status(code)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from(answer.to_string())))
                                .unwrap(),
                        )
                    }
                });
            tokio::spawn(async move {
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (url, seen)
}

fn http() -> reqwest::Client {
    // reqwest, built without a crypto provider, needs one for its clients.
    let _ = rustls::crypto::ring::default_provider().install_default();
    dine::push::http_client().unwrap()
}

#[tokio::test]
async fn dined_mints_an_access_token_with_the_key() {
    let k = rsa_key();
    let (url, seen) = token_endpoint(k.public_der.clone()).await;
    let key = ServiceAccountKey::parse(&key_json(&k, &url)).unwrap();
    let fresh = dine::gcp::mint(&http(), &key, &[CLOUD.to_owned()], NOW)
        .await
        .unwrap();
    assert_eq!(fresh.access_token, REAL);
    assert_eq!(fresh.expires, NOW + 3599);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["iss"], EMAIL);
    assert_eq!(seen[0]["aud"], url);
}

#[tokio::test]
async fn a_key_whose_token_endpoint_is_not_https_is_never_sent_an_assertion() {
    let k = rsa_key();
    let key = ServiceAccountKey::parse(&key_json(&k, "http://token.example.com/token")).unwrap();
    match dine::gcp::mint(&http(), &key, &[CLOUD.to_owned()], NOW).await {
        Err(RefreshError::Refused(why)) => assert!(why.contains("https"), "{why}"),
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// The identity a sandbox holds: its real token expires in half an hour.
fn identity() -> Identity {
    Identity {
        credential: "gcp-demo".into(),
        email: EMAIL.into(),
        project_id: "demo-project".into(),
        numeric_project_id: None,
        scopes: vec![CLOUD.into()],
        placeholder: PLACEHOLDER.into(),
        expires: unix_now() + 1800,
    }
}

/// The metadata server for one sandbox, on a loopback port, logging every
/// request.
async fn metadata(id: Option<Identity>) -> (Arc<MetadataServer>, String, Arc<Mutex<Vec<Entry>>>) {
    let log: Arc<Mutex<Vec<Entry>>> = Arc::default();
    let l2 = log.clone();
    let m = Arc::new(MetadataServer::new(Box::new(move |e| {
        l2.lock().unwrap().push(e)
    })));
    m.set(id.into_iter().collect());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let mm = m.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let mm = mm.clone();
            tokio::spawn(async move { mm.serve(c).await });
        }
    });
    (m, base, log)
}

/// A GET the way Google's libraries ask the metadata server.
async fn ask(base: &str, path: &str) -> (u16, Option<String>, String) {
    let r = http()
        .get(format!("{base}{path}"))
        .header("Metadata-Flavor", "Google")
        .send()
        .await
        .unwrap();
    let flavor = r
        .headers()
        .get("metadata-flavor")
        .map(|v| v.to_str().unwrap().to_owned());
    (r.status().as_u16(), flavor, r.text().await.unwrap())
}

const TOKEN: &str = "/computeMetadata/v1/instance/service-accounts/default/token";

#[tokio::test]
async fn the_token_endpoint_hands_out_the_placeholder_with_the_real_tokens_lifetime() {
    let (_m, base, _) = metadata(Some(identity())).await;
    let (code, flavor, body) = ask(&base, TOKEN).await;
    assert_eq!(code, 200, "{body}");
    assert_eq!(flavor.as_deref(), Some("Google"));
    let t: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(t["access_token"], PLACEHOLDER);
    assert_eq!(t["token_type"], "Bearer");
    let left = t["expires_in"].as_u64().unwrap();
    assert!((1790..=1800).contains(&left), "expires_in {left}");
}

#[tokio::test]
async fn the_server_answers_what_google_libraries_and_gcloud_read() {
    let mut id = identity();
    id.numeric_project_id = Some("123456789012".into());
    let (_m, base, _) = metadata(Some(id)).await;
    let v1 = "/computeMetadata/v1";
    let ok = |path: &'static str, want: &'static str| {
        let base = base.clone();
        async move {
            let (code, flavor, body) = ask(&base, path).await;
            assert_eq!(
                (code, flavor.as_deref()),
                (200, Some("Google")),
                "{path}: {body}"
            );
            assert_eq!(body, want, "{path}");
        }
    };
    // google-auth (Python) pings the root; Node probes `instance`.
    let (code, flavor, _) = ask(&base, "/").await;
    assert_eq!((code, flavor.as_deref()), (200, Some("Google")));
    let (code, _, _) = ask(&base, &format!("{v1}/instance")).await;
    assert_eq!(code, 200);
    // gcloud lists the accounts and uses one only if it is listed.
    ok(
        "/computeMetadata/v1/instance/service-accounts/",
        "default/\nbuilder@demo-project.iam.gserviceaccount.com/\n",
    )
    .await;
    ok(
        "/computeMetadata/v1/instance/service-accounts/default/email",
        EMAIL,
    )
    .await;
    ok(
        "/computeMetadata/v1/instance/service-accounts/builder@demo-project.iam.gserviceaccount.com/email",
        EMAIL,
    )
    .await;
    ok(
        "/computeMetadata/v1/instance/service-accounts/default/scopes",
        "https://www.googleapis.com/auth/cloud-platform\n",
    )
    .await;
    ok("/computeMetadata/v1/project/project-id", "demo-project").await;
    // gcloud decides it is on GCE only when this is all digits.
    ok(
        "/computeMetadata/v1/project/numeric-project-id",
        "123456789012",
    )
    .await;
    ok(
        "/computeMetadata/v1/universe/universe-domain",
        "googleapis.com",
    )
    .await;

    // google-auth reads the account as JSON, and decodes it only when the
    // answer says it is JSON.
    let r = http()
        .get(format!(
            "{base}{v1}/instance/service-accounts/default/?recursive=true"
        ))
        .header("Metadata-Flavor", "Google")
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()["content-type"], "application/json");
    let a: serde_json::Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
    assert_eq!(a["email"], EMAIL);
    assert_eq!(a["aliases"], serde_json::json!(["default"]));
    assert_eq!(a["scopes"], serde_json::json!([CLOUD]));
    assert!(a.get("token").is_none() && !a.to_string().contains(PLACEHOLDER));

    // The token answer is JSON too, with or without the scopes asked.
    let r = http()
        .get(format!("{base}{TOKEN}?scopes={CLOUD}"))
        .header("Metadata-Flavor", "Google")
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()["content-type"], "application/json");
    let t: serde_json::Value = serde_json::from_str(&r.text().await.unwrap()).unwrap();
    assert_eq!(t["access_token"], PLACEHOLDER);
}

#[tokio::test]
async fn an_unknown_project_number_is_not_made_up() {
    let (_m, base, _) = metadata(Some(identity())).await;
    let (code, _, _) = ask(&base, "/computeMetadata/v1/project/numeric-project-id").await;
    assert_eq!(code, 404);
}

#[tokio::test]
async fn a_request_without_the_metadata_flavor_header_is_refused() {
    let (_m, base, _) = metadata(Some(identity())).await;
    let r = http().get(format!("{base}{TOKEN}")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403);
    assert!(!r.text().await.unwrap().contains(PLACEHOLDER));
    // GCE also refuses anything that came through a proxy.
    let r = http()
        .get(format!("{base}{TOKEN}"))
        .header("Metadata-Flavor", "Google")
        .header("X-Forwarded-For", "203.0.113.7")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 403);
}

#[tokio::test]
async fn identity_tokens_are_refused_since_one_is_a_real_credential() {
    let (_m, base, _) = metadata(Some(identity())).await;
    for account in ["default", EMAIL] {
        let (code, flavor, body) = ask(
            &base,
            &format!(
                "/computeMetadata/v1/instance/service-accounts/{account}/identity?audience=https://example.com"
            ),
        )
        .await;
        // 404, not 403: gcloud asks for one on every refresh and carries
        // on after a 404, but stops on a 403.
        assert_eq!(code, 404, "{body}");
        assert_eq!(flavor.as_deref(), Some("Google"));
        assert!(body.contains("dine"), "{body}");
    }
}

#[tokio::test]
async fn every_request_lands_in_the_audit_log_refused_ones_with_why() {
    let (_m, base, log) = metadata(Some(identity())).await;
    ask(&base, TOKEN).await;
    ask(
        &base,
        "/computeMetadata/v1/instance/service-accounts/default/identity?audience=https://example.com",
    )
    .await;
    http().get(format!("{base}{TOKEN}")).send().await.unwrap();
    let log = log.lock().unwrap();
    let seen: Vec<(&str, &str, &str, Option<u16>, bool)> = log
        .iter()
        .map(|e| {
            (
                e.service.as_str(),
                e.credential.as_str(),
                e.action.as_str(),
                e.status,
                e.refused.is_some(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("gcp", "gcp-demo", "token", Some(200), false),
            ("gcp", "gcp-demo", "identity", Some(404), true),
            ("gcp", "gcp-demo", "token", Some(403), true),
        ]
    );
    assert_eq!(log[0].resource, "instance/service-accounts/default/token");
    assert!(log[1].path.contains("audience=https://example.com"));
    assert!(log.iter().all(|e| !format!("{e:?}").contains(PLACEHOLDER)));
}

#[tokio::test]
async fn taking_the_identity_away_stops_the_placeholder_at_once() {
    let (m, base, _) = metadata(Some(identity())).await;
    assert_eq!(ask(&base, TOKEN).await.0, 200);
    m.set(Vec::new());
    let (code, _, body) = ask(&base, TOKEN).await;
    assert_eq!(code, 404);
    assert!(!body.contains(PLACEHOLDER));
}

#[test]
fn dined_refreshes_the_real_token_well_before_any_client_would() {
    // Node's google-auth refreshes 5 minutes early: dined must already have
    // a fresh token by then, or Node would ask again and again.
    assert!(!dine::gcp::due(NOW + 30 * 60, NOW));
    assert!(dine::gcp::due(NOW + 6 * 60, NOW));
    assert!(dine::gcp::due(NOW, NOW));
}
