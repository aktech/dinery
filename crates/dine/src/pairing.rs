//! One-time invite codes for machines joining the fleet. Only their
//! SHA-256 is kept.

use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const CODE_TTL: Duration = Duration::from_secs(10 * 60);
/// Wrong guesses before every open code is thrown away.
pub const BURN_AFTER: u32 = 5;

#[derive(Debug, thiserror::Error)]
pub enum PairError {
    #[error("this invite is wrong, used or expired. Run `dine invite` for a new one.")]
    Invalid,
}

struct Pending {
    hash: [u8; 32],
    expires: Instant,
}

#[derive(Default)]
pub struct Pairings {
    pending: Vec<Pending>,
    failures: u32,
}

impl Pairings {
    /// 128 random bits as 26 lowercase base32 characters.
    pub fn create(&mut self, now: Instant) -> String {
        let mut b = [0u8; 16];
        getrandom::fill(&mut b).expect("OS random source");
        let code = data_encoding::BASE32_NOPAD.encode(&b).to_ascii_lowercase();
        self.pending.retain(|p| p.expires > now);
        // Wrong guesses count against the codes that were open when they happened.
        self.failures = 0;
        self.pending.push(Pending {
            hash: hash(&code),
            expires: now + CODE_TTL,
        });
        code
    }

    pub fn redeem(&mut self, code: &str, now: Instant) -> Result<(), PairError> {
        self.pending.retain(|p| p.expires > now);
        let h = hash(&code.trim().to_ascii_lowercase());
        // Compare against every code so timing does not reveal which matched.
        let mut found = None;
        for (i, p) in self.pending.iter().enumerate() {
            if bool::from(p.hash.ct_eq(&h)) {
                found = Some(i);
            }
        }
        match found {
            Some(i) => {
                self.pending.remove(i);
                Ok(())
            }
            None => {
                self.failures += 1;
                if self.failures >= BURN_AFTER {
                    self.pending.clear();
                    self.failures = 0;
                }
                Err(PairError::Invalid)
            }
        }
    }
}

fn hash(code: &str) -> [u8; 32] {
    Sha256::digest(code.as_bytes()).into()
}
