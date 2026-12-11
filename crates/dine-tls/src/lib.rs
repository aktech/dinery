//! The rustls crypto provider every TLS and QUIC connection of dinery uses:
//! ring's, with the post-quantum hybrid key exchange X25519MLKEM768 offered
//! first (docs/notes/post-quantum.md).
//!
//! X25519MLKEM768 here is ring's X25519 and RustCrypto's pure-Rust
//! `ml-kem`, so the same code runs natively and in the browser's wasm. The
//! construction follows noq's `ring-ml-kem` (noq-proto 1.7.0,
//! `crypto/rustls/x25519mlkem768.rs`, MIT or Apache-2.0), which iroh 1.7.0
//! uses; once dinery is on that iroh, its group can replace this one.

use ml_kem::ml_kem_768::{DecapsulationKey, EncapsulationKey};
use ml_kem::{Decapsulate, Generate, KeyExport, TryKeyInit};
use rustls::crypto::ring::kx_group;
use rustls::crypto::{
    ActiveKeyExchange, CompletedKeyExchange, CryptoProvider, SharedSecret, SupportedKxGroup,
};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use std::sync::Arc;
use zeroize::Zeroizing;

/// ring's provider with X25519MLKEM768 first, then ring's own groups
/// (X25519, P-256, P-384). A peer that knows only those, such as an older
/// dinery or a server without post-quantum support, still connects, with
/// X25519; one that knows X25519MLKEM768 gets it.
#[allow(clippy::disallowed_methods)] // the one place it is built on
pub fn provider() -> Arc<CryptoProvider> {
    let mut p = rustls::crypto::ring::default_provider();
    p.kx_groups.insert(0, X25519MLKEM768);
    Arc::new(p)
}

const MLKEM768_ENCAPSULATION_KEY_LEN: usize = 1184;
const MLKEM768_CIPHERTEXT_LEN: usize = 1088;
const X25519_LEN: usize = 32;
const INVALID_KEY_SHARE: Error = Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare);

/// The hybrid key exchange X25519MLKEM768 (draft-ietf-tls-ecdhe-mlkem):
/// the client's share is an ML-KEM-768 encapsulation key then an X25519
/// public key, the server's an ML-KEM-768 ciphertext then an X25519 public
/// key, and the secret the ML-KEM secret then the X25519 secret.
pub static X25519MLKEM768: &dyn SupportedKxGroup = &Hybrid;

#[derive(Debug)]
struct Hybrid;

impl SupportedKxGroup for Hybrid {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let x25519 = kx_group::X25519.start()?;
        let ml_kem = DecapsulationKey::try_generate().map_err(|_| Error::FailedToGetRandomBytes)?;
        let share = [
            ml_kem.encapsulation_key().to_bytes().as_slice(),
            x25519.pub_key(),
        ]
        .concat();
        Ok(Box::new(HybridClient {
            x25519,
            ml_kem,
            share,
        }))
    }

    fn start_and_complete(&self, client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        let (ml_kem_share, x25519_share) = split(client_share, MLKEM768_ENCAPSULATION_KEY_LEN)?;
        // Runs FIPS 203's encapsulation key check (section 7.2).
        let ml_kem =
            EncapsulationKey::new_from_slice(ml_kem_share).map_err(|_| INVALID_KEY_SHARE)?;
        let x25519 = kx_group::X25519.start_and_complete(x25519_share)?;
        // ml-kem's own `encapsulate` panics when the system RNG fails; this
        // draws the same 32 random bytes itself, so the handshake fails instead.
        let mut m = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut m[..]).map_err(|_| Error::FailedToGetRandomBytes)?;
        let (ciphertext, ml_kem_secret) = ml_kem.encapsulate_deterministic(&(*m).into());
        let ml_kem_secret = Zeroizing::new(ml_kem_secret);
        Ok(CompletedKeyExchange {
            group: self.name(),
            pub_key: [ciphertext.as_slice(), &x25519.pub_key].concat(),
            secret: combine(&ml_kem_secret, &x25519.secret),
        })
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

struct HybridClient {
    x25519: Box<dyn ActiveKeyExchange>,
    ml_kem: DecapsulationKey,
    share: Vec<u8>,
}

impl ActiveKeyExchange for HybridClient {
    fn complete(self: Box<Self>, server_share: &[u8]) -> Result<SharedSecret, Error> {
        let (ml_kem_share, x25519_share) = split(server_share, MLKEM768_CIPHERTEXT_LEN)?;
        let ml_kem_secret = Zeroizing::new(
            self.ml_kem
                .decapsulate_slice(ml_kem_share)
                .map_err(|_| INVALID_KEY_SHARE)?,
        );
        let x25519_secret = self.x25519.complete(x25519_share)?;
        Ok(combine(&ml_kem_secret, &x25519_secret))
    }

    /// The X25519 half, which rustls also sends as a share of its own: a
    /// server without X25519MLKEM768 then picks X25519 with no extra round trip.
    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((self.x25519.group(), self.x25519.pub_key()))
    }

    fn complete_hybrid_component(
        self: Box<Self>,
        server_share: &[u8],
    ) -> Result<SharedSecret, Error> {
        self.x25519.complete(server_share)
    }

    fn pub_key(&self) -> &[u8] {
        &self.share
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

fn split(share: &[u8], ml_kem_len: usize) -> Result<(&[u8], &[u8]), Error> {
    share
        .split_at_checked(ml_kem_len)
        .filter(|(_, x25519)| x25519.len() == X25519_LEN)
        .ok_or(INVALID_KEY_SHARE)
}

fn combine(ml_kem_secret: &[u8], x25519_secret: &SharedSecret) -> SharedSecret {
    SharedSecret::from([ml_kem_secret, x25519_secret.secret_bytes()].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_of_the_wrong_length_is_refused_by_either_side() {
        let client = X25519MLKEM768.start().unwrap();
        let share = client.pub_key();
        for bad in [&share[..share.len() - 1], &[share, &[0]].concat(), &[]] {
            assert_eq!(
                X25519MLKEM768.start_and_complete(bad).err(),
                Some(INVALID_KEY_SHARE)
            );
        }
        let reply = X25519MLKEM768.start_and_complete(share).unwrap().pub_key;
        for bad in [&reply[..reply.len() - 1], &[&reply[..], &[0]].concat(), &[]] {
            let client = X25519MLKEM768.start().unwrap();
            assert_eq!(client.complete(bad).err(), Some(INVALID_KEY_SHARE));
        }
    }

    /// FIPS 203's check: every 12-bit coefficient of the encapsulation key
    /// is below the modulus 3329.
    #[test]
    fn an_encapsulation_key_with_a_coefficient_out_of_range_is_refused() {
        let client = X25519MLKEM768.start().unwrap();
        for (coefficient, refused) in [(3328_u16, false), (3329, true), (4095, true)] {
            let [low, high] = coefficient.to_le_bytes();
            let mut share = client.pub_key().to_vec();
            share[0] = low;
            share[1] = (share[1] & 0xf0) | high;
            let got = X25519MLKEM768.start_and_complete(&share).err();
            assert_eq!(got.is_some(), refused, "coefficient {coefficient}: {got:?}");
        }
    }

    /// An X25519 half of small order (all-zero output) is refused, by the
    /// server and the client.
    #[test]
    fn an_x25519_half_of_small_order_is_refused() {
        let mut one = [0u8; X25519_LEN];
        one[0] = 1;
        for small in [[0u8; X25519_LEN], one] {
            let client = X25519MLKEM768.start().unwrap();
            let mut share = client.pub_key().to_vec();
            share[MLKEM768_ENCAPSULATION_KEY_LEN..].copy_from_slice(&small);
            assert_eq!(
                X25519MLKEM768.start_and_complete(&share).err(),
                Some(INVALID_KEY_SHARE)
            );

            let mut reply = X25519MLKEM768
                .start_and_complete(client.pub_key())
                .unwrap()
                .pub_key;
            reply[MLKEM768_CIPHERTEXT_LEN..].copy_from_slice(&small);
            assert_eq!(client.complete(&reply).err(), Some(INVALID_KEY_SHARE));
        }
    }

    /// The ML-KEM half matters: a ciphertext changed in transit gives the
    /// client a different secret (ML-KEM's implicit rejection), so the
    /// handshake's Finished check fails instead of agreeing on X25519 alone.
    #[test]
    fn a_tampered_ciphertext_gives_a_different_secret() {
        let client = X25519MLKEM768.start().unwrap();
        let server = X25519MLKEM768.start_and_complete(client.pub_key()).unwrap();
        let mut reply = server.pub_key.clone();
        reply[0] ^= 1;
        let secret = client.complete(&reply).unwrap();
        assert_ne!(secret.secret_bytes(), server.secret.secret_bytes());
        assert_eq!(
            secret.secret_bytes()[32..],
            server.secret.secret_bytes()[32..]
        );
    }
}
