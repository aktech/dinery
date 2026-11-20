//! Azure with no client secret: dined makes an RSA key and a certificate
//! for the owner's Entra app, keeps the key, and signs a short-lived client
//! assertion (RFC 7523, Entra's "certificate credentials") for every token
//! it asks for. Against a stand-in for Entra's token endpoint.

use dine::azure::{self, ClientAuth, ServicePrincipal};
use dine::azure_cert::AppKey;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::net::TcpListener;

const TENANT: &str = "00000000-0000-0000-0000-000000000000";
const CLIENT: &str = "11111111-1111-1111-1111-111111111111";

/// One key for the whole file: making an RSA key takes a while.
fn key() -> &'static AppKey {
    static K: OnceLock<AppKey> = OnceLock::new();
    K.get_or_init(|| AppKey::new("dine test app", 1_000).unwrap())
}

fn b64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).unwrap()
}

/// The JWT's header and claims, after checking its signature with `public`.
fn verified(jwt: &str, public: &[u8]) -> (serde_json::Value, serde_json::Value) {
    let parts: Vec<&str> = jwt.split('.').collect();
    assert_eq!(parts.len(), 3, "{jwt}");
    let signed = format!("{}.{}", parts[0], parts[1]);
    ring::signature::UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, public)
        .verify(signed.as_bytes(), &b64(parts[2]))
        .expect("signed with the app key");
    (
        serde_json::from_slice(&b64(parts[0])).unwrap(),
        serde_json::from_slice(&b64(parts[1])).unwrap(),
    )
}

#[test]
fn the_assertion_is_signed_by_the_certificates_key_for_one_token_endpoint() {
    let k = key();
    let url = format!("https://login.example.com/{TENANT}/oauth2/v2.0/token");
    let jwt = k.assertion(CLIENT, &url, 5_000).unwrap();
    let (head, claims) = verified(&jwt, &k.public_key());
    assert_eq!(head["alg"], "RS256");
    assert_eq!(head["typ"], "JWT");
    // Entra finds the certificate by its SHA-1 thumbprint.
    let thumb = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &k.cert_der());
    assert_eq!(
        head["x5t"],
        data_encoding::BASE64URL_NOPAD.encode(thumb.as_ref())
    );
    assert_eq!(
        k.thumbprint(),
        data_encoding::HEXUPPER.encode(thumb.as_ref())
    );
    assert_eq!(claims["aud"], url);
    assert_eq!(claims["iss"], CLIENT);
    assert_eq!(claims["sub"], CLIENT);
    assert_eq!(claims["nbf"], 5_000);
    // Good for minutes only, and never twice the same.
    let exp = claims["exp"].as_u64().unwrap();
    assert!(exp > 5_000 && exp <= 5_000 + 600, "{exp}");
    let again = k.assertion(CLIENT, &url, 5_000).unwrap();
    let (_, other) = verified(&again, &k.public_key());
    assert_ne!(claims["jti"], other["jti"]);
}

#[test]
fn the_certificate_holds_the_key_that_signs_and_says_when_it_ends() {
    let k = key();
    let der = k.cert_der();
    // The certificate's public key is the signing key's.
    let public = k.public_key();
    assert!(der.windows(public.len()).any(|w| w == public.as_slice()));
    let pem = k.cert_pem();
    assert!(pem.starts_with("-----BEGIN CERTIFICATE-----"), "{pem}");
    assert!(!pem.contains("PRIVATE"));
    // Ten years from when it was made.
    assert!(k.expires() > 1_000 + 9 * 365 * 86_400);
}

#[test]
fn a_key_kept_and_read_back_signs_the_same_and_never_shows_in_debug() {
    let k = key();
    let value = k.to_value();
    let back = AppKey::from_value(&value).unwrap();
    assert_eq!(back.public_key(), k.public_key());
    assert_eq!(back.cert_der(), k.cert_der());
    let jwt = back
        .assertion(CLIENT, "https://login.example.com/t", 1)
        .unwrap();
    verified(&jwt, &k.public_key());
    let shown = format!("{back:?}");
    assert!(shown.contains(&k.thumbprint()), "{shown}");
    assert!(!shown.contains(&value[..40]), "{shown}");
    assert!(AppKey::from_value("not a key").is_err());
}

/// Each token request's form.
type Forms = Arc<Mutex<Vec<HashMap<String, String>>>>;

/// A stand-in for Entra's token endpoint: takes a client assertion that
/// verifies with `public`, for `CLIENT`, addressed to itself.
async fn fake_entra(public: Vec<u8>) -> (String, Forms) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let seen: Forms = Arc::default();
    let (s, me) = (seen.clone(), base.clone());
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (seen, public, me) = (s.clone(), public.clone(), me.clone());
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: Request<Incoming>| {
                    let (seen, public, me) = (seen.clone(), public.clone(), me.clone());
                    async move {
                        let url = format!("{me}{}", req.uri().path());
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let form: HashMap<String, String> = form_urlencoded::parse(&body)
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                        seen.lock().unwrap().push(form.clone());
                        let ok = form.get("client_assertion_type").map(String::as_str)
                            == Some("urn:ietf:params:oauth:client-assertion-type:jwt-bearer")
                            && form.get("client_id").map(String::as_str) == Some(CLIENT)
                            && form.get("client_assertion").is_some_and(|a| {
                                std::panic::catch_unwind(|| verified(a, &public))
                                    .is_ok_and(|(_, c)| c["aud"] == url && c["sub"] == CLIENT)
                            });
                        let (status, json) = match ok {
                            true => (
                                200,
                                r#"{"token_type":"Bearer","expires_in":3599,"access_token":"real-azure-token-0123456789"}"#,
                            ),
                            false => (
                                401,
                                r#"{"error":"invalid_client","error_description":"AADSTS700027: Client assertion failed signature validation."}"#,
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
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (base, seen)
}

fn http() -> reqwest::Client {
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(rustls::RootCertStore::empty())
    .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(cfg)
        .build()
        .unwrap()
}

fn sp(authority: &str, k: &AppKey) -> ServicePrincipal {
    ServicePrincipal {
        authority: authority.into(),
        tenant: TENANT.into(),
        client_id: CLIENT.into(),
        auth: ClientAuth::Certificate(Arc::new(k.clone())),
    }
}

#[tokio::test]
async fn minting_with_the_certificate_sends_an_assertion_and_no_secret() {
    let k = key();
    let (authority, seen) = fake_entra(k.public_key()).await;
    let arm = azure::resource("https://management.azure.com").unwrap();
    let fresh = azure::mint(&http(), &sp(&authority, k), arm, 1_000)
        .await
        .unwrap();
    assert_eq!(fresh.access_token, "real-azure-token-0123456789");
    let form = seen.lock().unwrap()[0].clone();
    assert_eq!(form["grant_type"], "client_credentials");
    assert_eq!(form["scope"], "https://management.azure.com/.default");
    assert!(!form.contains_key("client_secret"));
}

#[tokio::test]
async fn an_assertion_from_another_key_is_refused_and_named_without_it() {
    let k = key();
    let other = AppKey::new("someone else", 1_000).unwrap();
    let (authority, _) = fake_entra(other.public_key()).await;
    let arm = azure::resource("https://management.azure.com").unwrap();
    let err = azure::mint(&http(), &sp(&authority, k), arm, 1_000)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, dine::oauth::RefreshError::Refused(w) if w.contains("AADSTS700027")),
        "{err}"
    );
}

#[tokio::test]
async fn an_assertion_never_goes_over_plain_http_to_another_machine() {
    let k = key();
    let arm = azure::resource("https://management.azure.com").unwrap();
    let err = azure::mint(&http(), &sp("http://login.example.com", k), arm, 1_000)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("https"), "{err}");
}

#[test]
fn only_https_or_this_machine_is_taken_read_as_a_url() {
    assert!(azure::https_or_local(
        "https://login.example.com/t/oauth2/v2.0/token"
    ));
    assert!(azure::https_or_local("http://127.0.0.1:8080/t"));
    assert!(!azure::https_or_local(
        "http://127.0.0.1:1@login.example.com/t"
    ));
    assert!(!azure::https_or_local("http://127.0.0.1.example.com/t"));
    assert!(!azure::https_or_local("http://login.example.com/t"));
    assert!(!azure::https_or_local("file:///etc/passwd"));
}
