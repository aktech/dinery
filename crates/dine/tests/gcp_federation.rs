//! Google Cloud without a key: the control plane is an OIDC identity that
//! a workload identity pool trusts. It signs a short JWT with a key only it
//! holds, trades it at Google's STS for a federated token, and uses that to
//! impersonate the service account (generateAccessToken). Google is faked
//! here at the HTTP boundary.

use dine::gcp::{Federation, federated_mint};
use dine::oauth::RefreshError;
use dine::oidc_issuer::SigningKey;
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const NOW: u64 = 1_800_000_000;
const FEDERATED: &str = "ya29.federated-sts-token";
const REAL: &str = "ya29.real-impersonated-token";
const EMAIL: &str = "dine-agents@demo-project.iam.gserviceaccount.com";
const CLOUD: &str = "https://www.googleapis.com/auth/cloud-platform";

fn http() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    dine::push::http_client().unwrap()
}

fn federation() -> Federation {
    Federation {
        project_number: "123456789012".into(),
        pool: "dine-a1b2c3".into(),
        provider: "dine".into(),
        issuer: "https://dine.invalid/a1b2c3".into(),
        subject: "dine:a1b2c3".into(),
        roles: vec![],
        act_as: None,
    }
}

fn b64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).unwrap()
}

/// Checks an ES256 JWT against the JWKS Google would hold, as Google does,
/// and returns its header and claims.
fn verify(jwt: &str, jwks: &serde_json::Value) -> (serde_json::Value, serde_json::Value) {
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3);
    let header: serde_json::Value = serde_json::from_slice(&b64(parts[0])).unwrap();
    let jwk = jwks["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kid"] == header["kid"])
        .expect("the JWT names a key of the JWKS");
    assert_eq!(jwk["kty"], "EC");
    assert_eq!(jwk["crv"], "P-256");
    let mut point = vec![4u8];
    point.extend(b64(jwk["x"].as_str().unwrap()));
    point.extend(b64(jwk["y"].as_str().unwrap()));
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &point)
        .verify(
            format!("{}.{}", parts[0], parts[1]).as_bytes(),
            &b64(parts[2]),
        )
        .expect("the signature verifies with the uploaded JWKS");
    (header, serde_json::from_slice(&b64(parts[1])).unwrap())
}

#[derive(Default)]
struct Seen {
    sts: Vec<std::collections::HashMap<String, String>>,
    impersonate: Vec<(String, Option<String>, serde_json::Value)>,
}

/// A fake Google: STS at /v1/token, IAM Credentials at
/// /v1/projects/-/serviceAccounts/EMAIL:generateAccessToken. `sts` and
/// `iam` are the status codes each answers.
async fn google(sts: u16, iam: u16) -> (String, Arc<Mutex<Seen>>) {
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let s = s.clone();
            let svc = hyper::service::service_fn(
                move |req: hyper::Request<hyper::body::Incoming>| {
                    let s = s.clone();
                    async move {
                        let path = req.uri().path().to_owned();
                        let auth = req
                            .headers()
                            .get("authorization")
                            .map(|v| v.to_str().unwrap().to_owned());
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let (code, answer) = if path == "/v1/token" {
                            s.lock()
                                .unwrap()
                                .sts
                                .push(form_urlencoded::parse(&body).into_owned().collect());
                            match sts {
                                200 => (
                                    200,
                                    serde_json::json!({
                                        "access_token": FEDERATED,
                                        "issued_token_type": "urn:ietf:params:oauth:token-type:access_token",
                                        "token_type": "Bearer",
                                        "expires_in": 3600,
                                    }),
                                ),
                                c => (
                                    c,
                                    serde_json::json!({"error": "invalid_grant", "error_description": "The audience in ID Token does not match"}),
                                ),
                            }
                        } else {
                            s.lock().unwrap().impersonate.push((
                                path,
                                auth,
                                serde_json::from_slice(&body).unwrap_or_default(),
                            ));
                            match iam {
                                200 => (
                                    200,
                                    serde_json::json!({
                                        "accessToken": REAL,
                                        "expireTime": "2027-01-15T08:00:00Z",
                                    }),
                                ),
                                c => (
                                    c,
                                    serde_json::json!({"error": {"code": c, "message": "Permission 'iam.serviceAccounts.getAccessToken' denied", "status": "PERMISSION_DENIED"}}),
                                ),
                            }
                        };
                        Ok::<_, std::convert::Infallible>(
                            hyper::Response::builder()
                                .status(code)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from(answer.to_string())))
                                .unwrap(),
                        )
                    }
                },
            );
            tokio::spawn(async move {
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (base, seen)
}

fn endpoints(base: &str) -> dine::gcp::Endpoints {
    dine::gcp::Endpoints {
        sts: format!("{base}/v1/token"),
        iam_credentials: base.to_owned(),
        ..dine::gcp::Endpoints::google()
    }
}

#[test]
fn the_signing_key_round_trips_through_its_sealed_value_and_shows_only_its_public_half() {
    let k = SigningKey::generate().unwrap();
    let back = SigningKey::from_value(&k.to_value()).unwrap();
    assert_eq!(k.kid(), back.kid());
    let jwks = k.jwks();
    let text = jwks.to_string();
    assert_eq!(jwks["keys"].as_array().unwrap().len(), 1);
    let jwk = &jwks["keys"][0];
    assert_eq!(jwk["alg"], "ES256");
    assert_eq!(jwk["use"], "sig");
    assert_eq!(jwk["kid"], k.kid());
    // Google takes only these fields in an uploaded JWKS.
    let fields: Vec<&String> = jwk.as_object().unwrap().keys().collect();
    for f in &fields {
        assert!(
            ["kty", "alg", "use", "kid", "x", "y", "crv"].contains(&f.as_str()),
            "{f}"
        );
    }
    assert!(!text.contains("\"d\""), "no private part: {text}");
    assert!(SigningKey::from_value("not a key").is_err());
}

#[test]
fn the_token_dine_signs_is_bound_to_the_pools_provider_and_the_accounts_subject() {
    let k = SigningKey::generate().unwrap();
    let f = federation();
    let jwt = dine::gcp::subject_token(&f, &k, NOW).unwrap();
    let (header, claims) = verify(&jwt, &k.jwks());
    assert_eq!(header["alg"], "ES256");
    assert_eq!(header["typ"], "JWT");
    assert_eq!(claims["iss"], "https://dine.invalid/a1b2c3");
    assert_eq!(claims["sub"], "dine:a1b2c3");
    assert_eq!(
        claims["aud"],
        "//iam.googleapis.com/projects/123456789012/locations/global/workloadIdentityPools/dine-a1b2c3/providers/dine"
    );
    assert_eq!(claims["iat"], NOW);
    // Short: it is good only for the exchange.
    assert_eq!(claims["exp"], NOW + 300);
    assert_eq!(
        f.principal(),
        "principal://iam.googleapis.com/projects/123456789012/locations/global/workloadIdentityPools/dine-a1b2c3/subject/dine:a1b2c3"
    );
}

#[tokio::test]
async fn dined_trades_its_own_token_at_sts_then_impersonates_the_service_account() {
    let k = SigningKey::generate().unwrap();
    let (base, seen) = google(200, 200).await;
    let fresh = federated_mint(
        &http(),
        &endpoints(&base),
        &federation(),
        &k,
        EMAIL,
        &[CLOUD.to_owned()],
        NOW,
    )
    .await
    .unwrap();
    assert_eq!(fresh.access_token, REAL);
    assert_eq!(
        fresh.expires,
        "2027-01-15T08:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second() as u64
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.sts.len(), 1);
    let f = &seen.sts[0];
    assert_eq!(
        f["grant_type"],
        "urn:ietf:params:oauth:grant-type:token-exchange"
    );
    assert_eq!(
        f["requested_token_type"],
        "urn:ietf:params:oauth:token-type:access_token"
    );
    assert_eq!(
        f["subject_token_type"],
        "urn:ietf:params:oauth:token-type:jwt"
    );
    assert_eq!(f["audience"], federation().audience());
    assert_eq!(f["scope"], CLOUD);
    let (_, claims) = verify(&f["subject_token"], &k.jwks());
    assert_eq!(claims["sub"], "dine:a1b2c3");
    assert_eq!(seen.impersonate.len(), 1);
    let (path, auth, body) = &seen.impersonate[0];
    assert_eq!(
        path,
        &format!("/v1/projects/-/serviceAccounts/{EMAIL}:generateAccessToken")
    );
    assert_eq!(auth.as_deref(), Some(&*format!("Bearer {FEDERATED}")));
    assert_eq!(body["scope"], serde_json::json!([CLOUD]));
    assert_eq!(body["lifetime"], "3600s");
}

#[tokio::test]
async fn google_refusing_dines_token_is_a_refusal_not_a_retry() {
    let k = SigningKey::generate().unwrap();
    let (base, seen) = google(400, 200).await;
    match federated_mint(
        &http(),
        &endpoints(&base),
        &federation(),
        &k,
        EMAIL,
        &[CLOUD.to_owned()],
        NOW,
    )
    .await
    {
        Err(RefreshError::Refused(why)) => assert!(why.contains("invalid_grant"), "{why}"),
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
    assert!(seen.lock().unwrap().impersonate.is_empty());
}

#[tokio::test]
async fn losing_the_right_to_impersonate_is_a_refusal_and_names_no_token() {
    let k = SigningKey::generate().unwrap();
    let (base, _) = google(200, 403).await;
    match federated_mint(
        &http(),
        &endpoints(&base),
        &federation(),
        &k,
        EMAIL,
        &[CLOUD.to_owned()],
        NOW,
    )
    .await
    {
        Err(RefreshError::Refused(why)) => {
            assert!(why.contains("PERMISSION_DENIED"), "{why}");
            assert!(!why.contains(FEDERATED), "{why}");
        }
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}

#[tokio::test]
async fn a_google_server_error_is_tried_again_later() {
    let k = SigningKey::generate().unwrap();
    let (base, _) = google(200, 503).await;
    let r = federated_mint(
        &http(),
        &endpoints(&base),
        &federation(),
        &k,
        EMAIL,
        &[CLOUD.to_owned()],
        NOW,
    )
    .await;
    assert!(matches!(r, Err(RefreshError::Failed(_))));
}

#[tokio::test]
async fn nothing_is_sent_to_an_endpoint_that_is_not_https() {
    let k = SigningKey::generate().unwrap();
    let e = dine::gcp::Endpoints {
        sts: "http://sts.example.com/v1/token".into(),
        ..dine::gcp::Endpoints::google()
    };
    let r = federated_mint(
        &http(),
        &e,
        &federation(),
        &k,
        EMAIL,
        &[CLOUD.to_owned()],
        NOW,
    )
    .await;
    match r {
        Err(RefreshError::Refused(why)) => assert!(why.contains("https"), "{why}"),
        other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_federation_with_a_malformed_part_is_refused() {
    let spec = |f: Federation| dine_proto::cloud::CloudSpec::Gcp {
        project_id: "demo-project".into(),
        client_email: EMAIL.into(),
        scopes: vec![],
        federation: Some(f),
    };
    assert_eq!(spec(federation()).problem(), None);
    for bad in [
        Federation {
            project_number: "12ab".into(),
            ..federation()
        },
        Federation {
            pool: "Dine/../x".into(),
            ..federation()
        },
        Federation {
            issuer: "http://dine.invalid".into(),
            ..federation()
        },
        Federation {
            subject: "".into(),
            ..federation()
        },
    ] {
        assert!(spec(bad).problem().is_some());
    }
}
