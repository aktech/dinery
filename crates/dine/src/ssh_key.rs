//! SSH keys as dined keeps them: Ed25519 only, made here or read from an
//! OpenSSH private key file (PROTOCOL.key: `openssh-key-v1`, unencrypted or
//! bcrypt-pbkdf with aes256-ctr, ssh-keygen's default). The private half
//! lives sealed in the control plane's vault and in dined's memory; it is
//! never written to a file or sent to a sandbox. Also the SSH wire helpers
//! the agent (`ssh_agent`) needs, and checking a server's host-key signature.

use ed25519_dalek::{Signer, SigningKey};
use sha2::Digest;

pub const ED25519: &str = "ssh-ed25519";
const ECDSA_P256: &str = "ecdsa-sha2-nistp256";

#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    #[error("this key is protected by a passphrase: give it to import the key")]
    NeedsPassphrase,
    #[error("the passphrase does not open this key")]
    WrongPassphrase,
    #[error("{0} keys are not supported: use an Ed25519 key (ssh-keygen -t ed25519)")]
    Unsupported(String),
    #[error("not an OpenSSH private key: {0}")]
    Malformed(&'static str),
}

/// An Ed25519 private key. Its memory is wiped when dropped.
pub struct PrivateKey {
    key: SigningKey,
    comment: String,
}

impl PrivateKey {
    pub fn generate() -> PrivateKey {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).expect("the system's random source");
        let key = SigningKey::from_bytes(&seed);
        seed.fill(0);
        PrivateKey {
            key,
            comment: String::new(),
        }
    }

    /// The comment the imported file carried (often user@host), else empty.
    pub fn comment(&self) -> &str {
        &self.comment
    }

    /// The SSH wire form of the public key (`string "ssh-ed25519", string key`).
    pub fn public_blob(&self) -> Vec<u8> {
        let mut b = Vec::new();
        put_str(&mut b, ED25519.as_bytes());
        put_str(&mut b, &self.key.verifying_key().to_bytes());
        b
    }

    /// One `authorized_keys` line.
    pub fn public_line(&self, comment: &str) -> String {
        let blob = data_encoding::BASE64.encode(&self.public_blob());
        let comment: String = comment.chars().filter(|c| !c.is_control()).collect();
        match comment.trim() {
            "" => format!("{ED25519} {blob}"),
            c => format!("{ED25519} {blob} {c}"),
        }
    }

    pub fn fingerprint(&self) -> String {
        fingerprint(&self.public_blob())
    }

    /// An SSH signature blob (`string "ssh-ed25519", string sig`) of `data`.
    pub fn sign(&self, data: &[u8]) -> Vec<u8> {
        let sig = self.key.sign(data).to_bytes();
        let mut b = Vec::new();
        put_str(&mut b, ED25519.as_bytes());
        put_str(&mut b, &sig);
        b
    }

    /// The value the vault keeps, sealed: one line, no file format.
    pub fn to_value(&self) -> String {
        format!(
            "ed25519:{}",
            data_encoding::BASE64.encode(&self.key.to_bytes())
        )
    }

    pub fn from_value(v: &str) -> Result<PrivateKey, KeyError> {
        let seed = v
            .strip_prefix("ed25519:")
            .and_then(|b| data_encoding::BASE64.decode(b.as_bytes()).ok())
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .ok_or(KeyError::Malformed("not a stored SSH key"))?;
        Ok(PrivateKey {
            key: SigningKey::from_bytes(&seed),
            comment: String::new(),
        })
    }

    /// Reads an OpenSSH private key file's text.
    pub fn from_openssh(text: &str, passphrase: Option<&str>) -> Result<PrivateKey, KeyError> {
        const BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
        const END: &str = "-----END OPENSSH PRIVATE KEY-----";
        let body = text
            .split_once(BEGIN)
            .and_then(|(_, r)| r.split_once(END))
            .map(|(b, _)| b)
            .ok_or(KeyError::Malformed("no OPENSSH PRIVATE KEY block"))?;
        let b64: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        let raw = data_encoding::BASE64
            .decode(b64.as_bytes())
            .map_err(|_| KeyError::Malformed("bad base64"))?;
        let mut r = Reader(
            raw.strip_prefix(b"openssh-key-v1\0".as_slice())
                .ok_or(KeyError::Malformed("not openssh-key-v1"))?,
        );
        let short = || KeyError::Malformed("truncated");
        let cipher = r.string().ok_or_else(short)?.to_vec();
        let kdf = r.string().ok_or_else(short)?.to_vec();
        let kdf_opts = r.string().ok_or_else(short)?.to_vec();
        if r.u32() != Some(1) {
            return Err(KeyError::Malformed("not exactly one key"));
        }
        let public = r.string().ok_or_else(short)?;
        let kind = Reader(public)
            .string()
            .ok_or(KeyError::Malformed("bad public key"))?;
        if kind != ED25519.as_bytes() {
            return Err(KeyError::Unsupported(
                String::from_utf8_lossy(kind).into_owned(),
            ));
        }
        let mut private = r.string().ok_or_else(short)?.to_vec();
        match (&cipher[..], &kdf[..]) {
            (b"none", b"none") => {}
            (b"aes256-ctr", b"bcrypt") => {
                let pass = passphrase
                    .filter(|p| !p.is_empty())
                    .ok_or(KeyError::NeedsPassphrase)?;
                let mut o = Reader(&kdf_opts);
                let (salt, rounds) = (o.string(), o.u32());
                let (Some(salt), Some(rounds)) = (salt, rounds) else {
                    return Err(KeyError::Malformed("bad kdf options"));
                };
                if rounds == 0 || rounds > 1 << 16 || private.len() % 16 != 0 {
                    return Err(KeyError::Malformed("bad kdf options"));
                }
                let mut km = zeroize_on_drop([0u8; 48]);
                bcrypt_pbkdf::bcrypt_pbkdf(pass, salt, rounds, &mut km.0)
                    .map_err(|_| KeyError::Malformed("bad kdf options"))?;
                use ctr::cipher::{KeyIvInit, StreamCipher};
                let mut c = ctr::Ctr128BE::<aes::Aes256>::new(km.0[..32].into(), km.0[32..].into());
                c.apply_keystream(&mut private);
            }
            (c, _) => {
                return Err(KeyError::Unsupported(format!(
                    "keys encrypted with {}",
                    String::from_utf8_lossy(c)
                )));
            }
        }
        let encrypted = cipher != b"none";
        let result = (|| {
            let mut p = Reader(&private);
            let (a, b) = (p.u32()?, p.u32()?);
            if a != b {
                return Some(Err(if encrypted {
                    KeyError::WrongPassphrase
                } else {
                    KeyError::Malformed("check bytes differ")
                }));
            }
            if p.string()? != ED25519.as_bytes() {
                return Some(Err(KeyError::Malformed("key types differ")));
            }
            let public = p.string()?;
            let secret = p.string()?;
            let comment = String::from_utf8_lossy(p.string()?).into_owned();
            let seed: [u8; 32] = secret.get(..32)?.try_into().ok()?;
            let key = SigningKey::from_bytes(&seed);
            if key.verifying_key().to_bytes() != public || secret.get(32..)? != public {
                return Some(Err(KeyError::Malformed("public and private halves differ")));
            }
            Some(Ok(PrivateKey { key, comment }))
        })();
        private.fill(0);
        result.unwrap_or(Err(KeyError::Malformed("truncated private section")))
    }
}

struct Wiped<const N: usize>([u8; N]);
impl<const N: usize> Drop for Wiped<N> {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}
fn zeroize_on_drop<const N: usize>(b: [u8; N]) -> Wiped<N> {
    Wiped(b)
}

/// `SHA256:<base64, no padding>` of a public key blob, as ssh-keygen prints.
pub fn fingerprint(blob: &[u8]) -> String {
    format!(
        "SHA256:{}",
        data_encoding::BASE64_NOPAD.encode(&sha2::Sha256::digest(blob))
    )
}

/// The key blob of a `known_hosts` / `authorized_keys` style line
/// (`type base64 [comment]`), when it is a host key type dine can check.
pub fn parse_public_line(line: &str) -> Option<Vec<u8>> {
    let mut parts = line.split_whitespace();
    let kind = parts.next()?;
    let blob = data_encoding::BASE64
        .decode(parts.next()?.as_bytes())
        .ok()?;
    let inner = Reader(&blob).string()?;
    (inner == kind.as_bytes() && [ED25519, ECDSA_P256].contains(&kind)).then_some(blob)
}

/// The `type base64` line of a host key blob.
pub fn public_line_of(blob: &[u8]) -> Option<String> {
    let kind = std::str::from_utf8(Reader(blob).string()?).ok()?.to_owned();
    Some(format!("{kind} {}", data_encoding::BASE64.encode(blob)))
}

/// Whether `sig` (an SSH signature blob) is `host_key`'s signature of
/// `data`. Ed25519 and ECDSA P-256 host keys; any other type is false.
pub fn verify(host_key: &[u8], sig: &[u8], data: &[u8]) -> bool {
    let (mut k, mut s) = (Reader(host_key), Reader(sig));
    let (Some(kind), Some(sig_kind), Some(sig_body)) = (k.string(), s.string(), s.string()) else {
        return false;
    };
    if kind != sig_kind {
        return false;
    }
    if kind == ED25519.as_bytes() {
        let Some(pk) = k.string().and_then(|b| <[u8; 32]>::try_from(b).ok()) else {
            return false;
        };
        let Ok(sig) = <[u8; 64]>::try_from(sig_body) else {
            return false;
        };
        let Ok(vk) = ed25519_dalek::VerifyingKey::from_bytes(&pk) else {
            return false;
        };
        return vk
            .verify_strict(data, &ed25519_dalek::Signature::from_bytes(&sig))
            .is_ok();
    }
    if kind == ECDSA_P256.as_bytes() {
        use p256::ecdsa::signature::Verifier;
        if k.string() != Some(b"nistp256".as_slice()) {
            return false;
        }
        let Some(point) = k.string() else {
            return false;
        };
        let Ok(vk) = p256::ecdsa::VerifyingKey::from_sec1_bytes(point) else {
            return false;
        };
        let mut rs = Reader(sig_body);
        let (Some(r), Some(s)) = (rs.string(), rs.string()) else {
            return false;
        };
        let scalar = |m: &[u8]| -> Option<[u8; 32]> {
            let m = m.strip_prefix(&[0]).unwrap_or(m);
            if m.len() > 32 {
                return None;
            }
            let mut out = [0u8; 32];
            out[32 - m.len()..].copy_from_slice(m);
            Some(out)
        };
        let (Some(r), Some(s)) = (scalar(r), scalar(s)) else {
            return false;
        };
        let Ok(sig) = p256::ecdsa::Signature::from_scalars(r, s) else {
            return false;
        };
        return vk.verify(data, &sig).is_ok();
    }
    false
}

/// Appends an SSH `string`: a 4-byte length, then the bytes.
pub fn put_str(b: &mut Vec<u8>, s: &[u8]) {
    b.extend_from_slice(&(s.len() as u32).to_be_bytes());
    b.extend_from_slice(s);
}

/// Reads SSH wire types; every read is bounds-checked and `None` past the end.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn u8(&mut self) -> Option<u8> {
        let (b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*b)
    }

    pub fn u32(&mut self) -> Option<u32> {
        let (b, rest) = self.0.split_at_checked(4)?;
        self.0 = rest;
        Some(u32::from_be_bytes(b.try_into().ok()?))
    }

    pub fn string(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        let (s, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(s)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
