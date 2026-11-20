//! Which device let which other device into the fleet (docs/pairing.md).
//! The fleet log records only the machine that signed an `AddClient`, so
//! each machine keeps, for the devices it added after a device approved
//! them, that device's key. When an approver leaves the fleet (revoked
//! here or on any machine), the devices it let in leave too, and so on
//! down the chain: a stolen phone's additions go with it.

use iroh::PublicKey;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PairedBy {
    /// Device key to the device key that approved it.
    by: BTreeMap<PublicKey, PublicKey>,
}

impl PairedBy {
    pub fn load(path: &Path) -> PairedBy {
        let list: Vec<(String, String)> = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        PairedBy {
            by: list
                .into_iter()
                .filter_map(|(d, a)| Some((d.parse().ok()?, a.parse().ok()?)))
                .collect(),
        }
    }

    pub fn to_json(&self) -> Vec<u8> {
        let list: Vec<(String, String)> = self
            .by
            .iter()
            .map(|(d, a)| (d.to_string(), a.to_string()))
            .collect();
        serde_json::to_vec(&list).expect("serializes")
    }

    /// `device` was let in on `approver`'s say.
    pub fn record(&mut self, device: PublicKey, approver: PublicKey) {
        self.by.insert(device, approver);
    }

    /// Who let `device` in, when a device did.
    pub fn approver(&self, device: &PublicKey) -> Option<PublicKey> {
        self.by.get(device).copied()
    }

    /// Devices still in the fleet whose approver is not: they must be
    /// revoked. Call again after revoking them, for the next link of a chain.
    pub fn orphans(&self, member: impl Fn(&PublicKey) -> bool) -> Vec<PublicKey> {
        self.by
            .iter()
            .filter(|(d, a)| member(d) && !member(a))
            .map(|(d, _)| *d)
            .collect()
    }

    /// Forgets devices that left the fleet, whatever made them leave.
    pub fn forget_gone(&mut self, member: impl Fn(&PublicKey) -> bool) {
        self.by.retain(|d, _| member(d));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;
    use std::collections::BTreeSet;

    fn k() -> PublicKey {
        SecretKey::generate().public()
    }

    #[test]
    fn revoking_an_approver_takes_the_chain_it_let_in() {
        let (phone, tablet, laptop, desk) = (k(), k(), k(), k());
        let mut p = PairedBy::default();
        p.record(tablet, phone);
        p.record(laptop, tablet);
        let mut members: BTreeSet<PublicKey> = [phone, tablet, laptop, desk].into();
        assert!(p.orphans(|x| members.contains(x)).is_empty());

        members.remove(&phone);
        assert_eq!(p.orphans(|x| members.contains(x)), vec![tablet]);
        members.remove(&tablet);
        assert_eq!(p.orphans(|x| members.contains(x)), vec![laptop]);
        members.remove(&laptop);
        assert!(p.orphans(|x| members.contains(x)).is_empty());
        assert!(
            members.contains(&desk),
            "a device nobody's approval let in stays"
        );
    }

    #[test]
    fn the_record_survives_a_restart_and_drops_what_left() {
        let (phone, tablet) = (k(), k());
        let mut p = PairedBy::default();
        p.record(tablet, phone);
        let path = std::env::temp_dir().join(format!("paired-by-{}.json", std::process::id()));
        std::fs::write(&path, p.to_json()).unwrap();
        let mut back = PairedBy::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.approver(&tablet), Some(phone));
        back.forget_gone(|_| false);
        assert_eq!(back, PairedBy::default());
        assert_eq!(
            PairedBy::load(Path::new("/nonexistent/x.json")),
            PairedBy::default()
        );
    }
}
