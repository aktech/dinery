//! Web Push from dined itself: payloads encrypted to the browser
//! (RFC 8291, aes128gcm) and signed requests (RFC 8292, VAPID). The push
//! service relays only ciphertext; no third-party push SDK is involved.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::{PublicKey, SecretKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

const B64: data_encoding::Encoding = data_encoding::BASE64URL_NOPAD;
const RECORD_SIZE: u32 = 4096;

/// Push services dined will send to. A device chooses the URL, so
/// dined must not POST to anything else, such as hosts on the local network.
const SERVICES: &[&str] = &[
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    "push.apple.com",
    "notify.windows.com",
];

#[derive(Debug, thiserror::Error)]
pub enum PushError {
    #[error("bad subscription key")]
    BadKey,
    #[error("{0} is not a push service dine sends to")]
    BadEndpoint(String),
    #[error("encryption failed")]
    Crypto,
}

/// A browser's push subscription, from `PushSubscription.toJSON()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

pub fn valid_endpoint(url: &str) -> bool {
    // Parse exactly as the HTTP client will, so `\` and other tricks cannot
    // make the checked host differ from the one dialed.
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = u.host_str() else {
        return false;
    };
    u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && url.starts_with("https://")
        && !url.contains('\\')
        && SERVICES
            .iter()
            .any(|s| host == *s || host.ends_with(&format!(".{s}")))
}

/// The application server key, shared by every machine in a fleet so one
/// browser subscription works with all of them.
pub struct VapidKey(SecretKey);

impl VapidKey {
    pub fn generate() -> VapidKey {
        loop {
            let mut b = [0u8; 32];
            getrandom::fill(&mut b).expect("OS random source");
            if let Ok(k) = SecretKey::from_slice(&b) {
                return VapidKey(k);
            }
        }
    }

    pub fn from_b64(s: &str) -> Result<VapidKey, PushError> {
        let b = B64.decode(s.as_bytes()).map_err(|_| PushError::BadKey)?;
        Ok(VapidKey(
            SecretKey::from_slice(&b).map_err(|_| PushError::BadKey)?,
        ))
    }

    pub fn to_b64(&self) -> String {
        B64.encode(&self.0.to_bytes())
    }

    /// The public key in the form `pushManager.subscribe` takes.
    pub fn public_b64(&self) -> String {
        B64.encode(self.0.public_key().to_sec1_point(false).as_bytes())
    }
}

/// `Authorization` header value for a request to `endpoint`.
pub fn vapid_header(key: &VapidKey, endpoint: &str, now: u64) -> Result<String, PushError> {
    let origin = endpoint.split('/').take(3).collect::<Vec<_>>().join("/");
    let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = serde_json::json!({ "aud": origin, "exp": now + 12 * 3600, "sub": "https://github.com/aktech/dinery" });
    let signed = format!("{header}.{}", B64.encode(claims.to_string().as_bytes()));
    let sig: p256::ecdsa::Signature = p256::ecdsa::SigningKey::from(&key.0).sign(signed.as_bytes());
    Ok(format!(
        "vapid t={signed}.{}, k={}",
        B64.encode(&sig.to_bytes()),
        key.public_b64()
    ))
}

/// Encrypts one message for a subscription. `as_private` and `salt` must be
/// fresh random values for every message; they are parameters for testing.
pub fn encrypt(
    payload: &[u8],
    ua_public: &[u8],
    auth: &[u8],
    as_private: &[u8],
    salt: &[u8; 16],
) -> Result<Vec<u8>, PushError> {
    if auth.len() != 16 {
        return Err(PushError::BadKey);
    }
    let ua = PublicKey::from_sec1_bytes(ua_public).map_err(|_| PushError::BadKey)?;
    let as_secret = SecretKey::from_slice(as_private).map_err(|_| PushError::BadKey)?;
    let as_public = as_secret.public_key().to_sec1_point(false);
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua.as_affine());

    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes())
        .expand(&key_info, &mut ikm)
        .map_err(|_| PushError::Crypto)?;
    let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|_| PushError::Crypto)?;
    prk.expand(b"Content-Encoding: nonce\0", &mut nonce)
        .map_err(|_| PushError::Crypto)?;

    let mut padded = payload.to_vec();
    padded.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| PushError::Crypto)?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), padded.as_slice())
        .map_err(|_| PushError::Crypto)?;

    let mut out = salt.to_vec();
    out.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    out.push(as_public.as_bytes().len() as u8);
    out.extend_from_slice(as_public.as_bytes());
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// What a notification says. Kept short: it travels through the push service.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub title: String,
    pub body: String,
    pub machine: String,
    pub agent: String,
    /// Where in the app a tap leads, as a path like `/a/<machine>/<agent>`.
    pub link: String,
}

/// Sends one notification. Returns the HTTP status from the push service;
/// 404 and 410 mean the subscription is gone.
pub async fn send(
    http: &reqwest::Client,
    key: &VapidKey,
    sub: &Subscription,
    msg: &Message,
    now: u64,
) -> anyhow::Result<u16> {
    if !valid_endpoint(&sub.endpoint) {
        return Err(PushError::BadEndpoint(sub.endpoint.clone()).into());
    }
    let ua = B64
        .decode(sub.p256dh.as_bytes())
        .map_err(|_| PushError::BadKey)?;
    let auth = B64
        .decode(sub.auth.as_bytes())
        .map_err(|_| PushError::BadKey)?;
    let ephemeral = VapidKey::generate();
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).expect("OS random source");
    let body = encrypt(
        serde_json::to_string(msg)?.as_bytes(),
        &ua,
        &auth,
        &ephemeral.0.to_bytes(),
        &salt,
    )?;
    let resp = http
        .post(&sub.endpoint)
        .header("authorization", vapid_header(key, &sub.endpoint, now)?)
        .header("content-encoding", "aes128gcm")
        .header("content-type", "application/octet-stream")
        .header("ttl", "86400")
        .header("urgency", "high")
        .body(body)
        .send()
        .await?;
    Ok(resp.status().as_u16())
}

/// TLS with the Mozilla root store, for every HTTPS client dined makes.
pub fn tls_config() -> anyhow::Result<rustls::ClientConfig> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    Ok(
        rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth(),
    )
}

/// An HTTPS client with the Mozilla root store, no redirects, and short timeouts.
pub fn http_client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config()?)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()?)
}
