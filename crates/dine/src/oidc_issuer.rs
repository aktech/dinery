//! The control plane as an OIDC identity a cloud trusts (workload identity
//! federation): a P-256 key made on the control plane, kept sealed in the
//! vault, whose public half the cloud is given once as a JWKS. dine signs
//! short ES256 JWTs with it and the cloud trades them for its own
//! short-lived credentials, so no cloud key or client secret exists.
//! One key per connected account: dropping the account's key revokes
//! dine's way in, whatever stays configured in the cloud.

use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use sha2::{Digest, Sha256};

/// How a sealed value starts, so a JSON key file is never read as one.
const PREFIX: &str = "dine-es256:";

pub struct SigningKey {
    pkcs8: Vec<u8>,
    pair: EcdsaKeyPair,
}

impl std::fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SigningKey")
            .field("kid", &self.kid())
            .finish_non_exhaustive()
    }
}

fn b64(b: &[u8]) -> String {
    data_encoding::BASE64URL_NOPAD.encode(b)
}

impl SigningKey {
    pub fn generate() -> Result<SigningKey, String> {
        let rng = SystemRandom::new();
        let doc = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| "could not make a signing key".to_owned())?;
        SigningKey::from_pkcs8(doc.as_ref().to_vec())
    }

    fn from_pkcs8(pkcs8: Vec<u8>) -> Result<SigningKey, String> {
        let pair = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &pkcs8,
            &SystemRandom::new(),
        )
        .map_err(|_| "the stored signing key is not a P-256 key".to_owned())?;
        Ok(SigningKey { pkcs8, pair })
    }

    /// What the vault keeps. Secret.
    pub fn to_value(&self) -> String {
        format!("{PREFIX}{}", data_encoding::BASE64.encode(&self.pkcs8))
    }

    pub fn from_value(v: &str) -> Result<SigningKey, String> {
        let der = v
            .strip_prefix(PREFIX)
            .and_then(|b| data_encoding::BASE64.decode(b.as_bytes()).ok())
            .ok_or_else(|| "the stored signing key is not readable".to_owned())?;
        SigningKey::from_pkcs8(der)
    }

    /// The uncompressed public point: 0x04, x, y.
    fn point(&self) -> &[u8] {
        self.pair.public_key().as_ref()
    }

    /// The key's id: the start of its public point's SHA-256.
    pub fn kid(&self) -> String {
        data_encoding::HEXLOWER.encode(&Sha256::digest(self.point())[..8])
    }

    /// The public half, as the JWKS a cloud is given. Only the fields
    /// Google takes: kty, alg, use, kid, crv, x, y.
    pub fn jwks(&self) -> serde_json::Value {
        let p = self.point();
        serde_json::json!({
            "keys": [{
                "kty": "EC",
                "alg": "ES256",
                "use": "sig",
                "kid": self.kid(),
                "crv": "P-256",
                "x": b64(&p[1..33]),
                "y": b64(&p[33..65]),
            }]
        })
    }

    /// `claims` signed as an ES256 JWT naming this key.
    pub fn sign(&self, claims: &serde_json::Value) -> Result<String, String> {
        let header = serde_json::json!({"alg": "ES256", "typ": "JWT", "kid": self.kid()});
        let signed = format!(
            "{}.{}",
            b64(header.to_string().as_bytes()),
            b64(claims.to_string().as_bytes())
        );
        let sig = self
            .pair
            .sign(&SystemRandom::new(), signed.as_bytes())
            .map_err(|_| "could not sign the token".to_owned())?;
        Ok(format!("{signed}.{}", b64(sig.as_ref())))
    }
}
