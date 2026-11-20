//! dine's certificate for the owner's Entra app: Azure with no client
//! secret. The control plane makes an RSA key (Entra takes RSA only for
//! client assertions) and a self-signed certificate for it; the owner adds
//! the certificate, which is public, to the app once. For every token
//! dined asks Entra for, it signs a client assertion good for minutes
//! (RFC 7523; Entra's "certificate credentials"), so no secret is ever
//! shown, copied, pasted or sent: the key stays sealed on the control
//! plane.
//!
//! The key is made with the `rsa` crate (ring cannot make RSA keys) and
//! used only by ring, which signs.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How long the certificate lasts.
const YEARS: i16 = 10;
/// How long an assertion is good for: Entra takes it once, at once.
const ASSERTION_SECS: u64 = 300;

#[derive(Serialize, Deserialize)]
struct Stored {
    /// PKCS#8 DER of the RSA key, base64.
    key: String,
    /// The certificate, DER, base64.
    cert: String,
    expires: u64,
}

/// The app's key and certificate.
#[derive(Clone)]
pub struct AppKey {
    pkcs8: Arc<Vec<u8>>,
    cert: Arc<Vec<u8>>,
    signer: Arc<ring::signature::RsaKeyPair>,
    expires: u64,
}

impl std::fmt::Debug for AppKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppKey")
            .field("thumbprint", &self.thumbprint())
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

fn ymd(t: jiff::Timestamp) -> (i32, u8, u8) {
    let d = t.to_zoned(jiff::tz::TimeZone::UTC).date();
    (d.year() as i32, d.month() as u8, d.day() as u8)
}

fn b64url(b: &[u8]) -> String {
    data_encoding::BASE64URL_NOPAD.encode(b)
}

impl AppKey {
    /// A new key and a certificate named `name`, valid from a day before
    /// `now` (Unix seconds) for ten years.
    pub fn new(name: &str, now: u64) -> anyhow::Result<AppKey> {
        use rsa::pkcs8::EncodePrivateKey as _;
        use rsa::{Generate as _, PrivateKey};
        let key = PrivateKey::try_generate().map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
        let pkcs8 = key
            .to_pkcs8_der()
            .map_err(|e| anyhow::anyhow!("encoding the key: {e}"))?
            .as_bytes()
            .to_vec();
        let start = jiff::Timestamp::from_second(now as i64 - 86400)?;
        let end = start
            .to_zoned(jiff::tz::TimeZone::UTC)
            .checked_add(jiff::Span::new().years(YEARS))?
            .timestamp();
        let (sy, sm, sd) = ymd(start);
        let (ey, em, ed) = ymd(end);
        let pair = rcgen::KeyPair::from_pkcs8_der_and_sign_algo(
            &rustls::pki_types::PrivatePkcs8KeyDer::from(pkcs8.as_slice()),
            &rcgen::PKCS_RSA_SHA256,
        )?;
        let mut p = rcgen::CertificateParams::new(Vec::<String>::new())?;
        p.distinguished_name.push(rcgen::DnType::CommonName, name);
        p.is_ca = rcgen::IsCa::ExplicitNoCa;
        p.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
        p.not_before = rcgen::date_time_ymd(sy, sm, sd);
        p.not_after = rcgen::date_time_ymd(ey, em, ed);
        let cert = p.self_signed(&pair)?;
        Self::of(pkcs8, cert.der().to_vec(), end.as_second() as u64).map_err(anyhow::Error::msg)
    }

    fn of(pkcs8: Vec<u8>, cert: Vec<u8>, expires: u64) -> Result<AppKey, String> {
        let signer = ring::signature::RsaKeyPair::from_pkcs8(&pkcs8)
            .map_err(|_| "the app's key is not a usable RSA key".to_owned())?;
        Ok(AppKey {
            pkcs8: Arc::new(pkcs8),
            cert: Arc::new(cert),
            signer: Arc::new(signer),
            expires,
        })
    }

    /// One line, as the vault keeps a secret.
    pub fn to_value(&self) -> String {
        let s = Stored {
            key: data_encoding::BASE64.encode(&self.pkcs8),
            cert: data_encoding::BASE64.encode(&self.cert),
            expires: self.expires,
        };
        data_encoding::BASE64.encode(serde_json::to_string(&s).unwrap_or_default().as_bytes())
    }

    /// Nothing secret is in an error.
    pub fn from_value(v: &str) -> Result<AppKey, String> {
        let unreadable = || "the stored Azure app key is unreadable".to_owned();
        let s: Stored = data_encoding::BASE64
            .decode(v.trim().as_bytes())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(unreadable)?;
        let d = |x: &str| {
            data_encoding::BASE64
                .decode(x.as_bytes())
                .map_err(|_| unreadable())
        };
        Self::of(d(&s.key)?, d(&s.cert)?, s.expires)
    }

    /// The certificate, DER. Public.
    pub fn cert_der(&self) -> Vec<u8> {
        self.cert.to_vec()
    }

    /// The certificate, PEM: what the owner adds to the app. Public.
    pub fn cert_pem(&self) -> String {
        crate::service_tls::pem("CERTIFICATE", &self.cert)
    }

    /// The key's public half (PKCS#1 RSAPublicKey DER).
    pub fn public_key(&self) -> Vec<u8> {
        self.signer.public().as_ref().to_vec()
    }

    /// The certificate's SHA-1 thumbprint in upper-case hex, as the Azure
    /// portal and `az ad app credential list` show it.
    pub fn thumbprint(&self) -> String {
        data_encoding::HEXUPPER.encode(self.sha1().as_ref())
    }

    fn sha1(&self) -> ring::digest::Digest {
        ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &self.cert)
    }

    /// When the certificate ends, Unix seconds.
    pub fn expires(&self) -> u64 {
        self.expires
    }

    /// The client assertion for app `client_id` at token endpoint
    /// `token_url`, made at `now` (Unix seconds): RS256, the certificate
    /// named by its thumbprint (`x5t`), good for five minutes, once.
    pub fn assertion(&self, client_id: &str, token_url: &str, now: u64) -> Result<String, String> {
        let mut jti = [0u8; 16];
        getrandom::fill(&mut jti).map_err(|_| "no randomness".to_owned())?;
        let head = serde_json::json!({
            "alg": "RS256",
            "typ": "JWT",
            "x5t": b64url(self.sha1().as_ref()),
        });
        let claims = serde_json::json!({
            "aud": token_url,
            "iss": client_id,
            "sub": client_id,
            "jti": data_encoding::HEXLOWER.encode(&jti),
            "nbf": now,
            "iat": now,
            "exp": now + ASSERTION_SECS,
        });
        let signed = format!(
            "{}.{}",
            b64url(head.to_string().as_bytes()),
            b64url(claims.to_string().as_bytes())
        );
        let mut sig = vec![0; self.signer.public().modulus_len()];
        self.signer
            .sign(
                &ring::signature::RSA_PKCS1_SHA256,
                &ring::rand::SystemRandom::new(),
                signed.as_bytes(),
                &mut sig,
            )
            .map_err(|_| "could not sign the client assertion".to_owned())?;
        Ok(format!("{signed}.{}", b64url(&sig)))
    }
}
