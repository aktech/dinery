//! The signed description of a build (`dine-update.json`), made by
//! scripts/release-manifest.sh in CI: a manifest and an ECDSA P-256
//! SHA-256 signature of its exact bytes, checked against pinned keys.

use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde::Deserialize;
use sha2::Digest;

/// The release keys every build trusts: crates/dine/release-key.pem. Its
/// private half exists only as CI's DINE_RELEASE_SIGNING_KEY secret.
const BUILT_IN: &str = include_str!("../../release-key.pem");

/// One or more public keys; a build verifies when any of them signed it,
/// so a new key can be added a release before the old one goes.
pub struct Keys(Vec<VerifyingKey>);

impl Keys {
    /// Every `PUBLIC KEY` PEM block in `pem`.
    pub fn parse(pem: &str) -> Result<Keys, String> {
        const BEGIN: &str = "-----BEGIN PUBLIC KEY-----";
        let mut keys = Vec::new();
        for block in pem.split(BEGIN).skip(1) {
            let block = format!("{BEGIN}{block}");
            let end = block
                .find("-----END PUBLIC KEY-----")
                .ok_or("a public key PEM block has no end")?;
            let block = &block[..end + "-----END PUBLIC KEY-----".len()];
            let k = VerifyingKey::from_public_key_pem(block)
                .map_err(|e| format!("not a P-256 public key: {e}"))?;
            keys.push(k);
        }
        Ok(Keys(keys))
    }

    pub fn built_in() -> Keys {
        Keys::parse(BUILT_IN).expect("release-key.pem holds P-256 public keys")
    }

    /// The built-in keys, and any in `extra` (a machine's
    /// `update-keys.pem`, for a key that is not built in yet).
    pub fn trusted(extra: &std::path::Path) -> Result<Keys, String> {
        let mut keys = Keys::built_in();
        if let Ok(pem) = std::fs::read_to_string(extra) {
            let more = Keys::parse(&pem).map_err(|e| format!("{}: {e}", extra.display()))?;
            keys.0.extend(more.0);
        }
        if keys.is_empty() {
            return Err(format!(
                "this build trusts no release key: crates/dine/release-key.pem has none (scripts/release-key.sh adds it), and {} names none",
                extra.display()
            ));
        }
        Ok(keys)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub channel: String,
    pub commit: String,
    pub serial: u64,
    pub version: String,
    /// dine and dine-guest.
    pub dine: Asset,
    /// The web app's files, for a separately hosted web app.
    pub web: Asset,
}

impl Manifest {
    pub fn build(&self) -> dine_proto::update::Build {
        dine_proto::update::Build {
            commit: self.commit.clone(),
            serial: self.serial,
            version: self.version.clone(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

impl Asset {
    /// Whether `bytes` are this file, as signed.
    pub fn check(&self, bytes: &[u8]) -> Result<(), String> {
        let sum = data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(bytes));
        if bytes.len() as u64 != self.size || sum != self.sha256 {
            return Err(format!(
                "{} does not match the signed checksum; not installing it",
                self.name
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Signed {
    manifest: String,
    signature: String,
}

/// The manifest in `json`, when one of `keys` signed it.
pub fn verify(json: &[u8], keys: &Keys) -> Result<Manifest, String> {
    let s: Signed =
        serde_json::from_slice(json).map_err(|e| format!("dine-update.json is not valid: {e}"))?;
    let der = data_encoding::BASE64
        .decode(s.signature.trim().as_bytes())
        .map_err(|_| "the build's signature is not base64".to_owned())?;
    let sig =
        Signature::from_der(&der).map_err(|_| "the build's signature is malformed".to_owned())?;
    if !keys
        .0
        .iter()
        .any(|k| k.verify(s.manifest.as_bytes(), &sig).is_ok())
    {
        return Err("the build's signature does not match any trusted release key".into());
    }
    let m: Manifest = serde_json::from_str(&s.manifest)
        .map_err(|e| format!("the signed manifest is not valid: {e}"))?;
    if m.format != 1 {
        return Err(format!(
            "the build's manifest is format {}; this dine reads format 1",
            m.format
        ));
    }
    let hex40 = m.commit.len() == 40 && m.commit.bytes().all(|b| b.is_ascii_hexdigit());
    let safe = |n: &str| {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if !hex40 || !safe(&m.dine.name) || !safe(&m.web.name) {
        return Err("the signed manifest names a bad commit or file".into());
    }
    Ok(m)
}
