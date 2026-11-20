//! The fleet: machines and clients that trust each other, as a set of
//! signed operations. See docs/internals.md, "Fleet".
//!
//! Membership is computed from the set, so logs merge by union in any order:
//! - The genesis machine is always a member and cannot be revoked.
//! - Revocations by any key that was ever added count, and are permanent.
//! - A key is a member when a chain of adds by unrevoked members leads to it
//!   from the genesis machine. Revoking a key drops what only it added.

use iroh::{PublicKey, SecretKey, Signature};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, thiserror::Error)]
pub enum FleetError {
    #[error("the signing key is not a member of this fleet")]
    NotMember,
    #[error("that key was revoked and cannot rejoin; sign the device in again to get a new key")]
    Revoked,
    #[error("the first machine of a fleet cannot be revoked")]
    Genesis,
    #[error("that log belongs to another fleet")]
    OtherFleet,
    #[error("bad fleet file: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("{0}")]
    BadName(String),
    #[error("another machine of the fleet is already called {0}")]
    NameTaken(String),
}

/// The longest machine name, in characters.
pub const MAX_NAME: usize = 32;

/// A machine name without the spaces around it, or why it cannot be one:
/// 1 to 32 letters, digits, spaces, dots, dashes and underscores.
pub fn check_name(name: &str) -> Result<&str, FleetError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(FleetError::BadName("a machine needs a name".into()));
    }
    if name.chars().count() > MAX_NAME {
        return Err(FleetError::BadName(format!(
            "a machine name has at most {MAX_NAME} characters"
        )));
    }
    if let Some(c) = name
        .chars()
        .find(|c| !(c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_')))
    {
        return Err(FleetError::BadName(format!(
            "{c:?} cannot be in a machine name: use letters, digits, spaces, dots, dashes and underscores"
        )));
    }
    Ok(name)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpKind {
    AddMachine { relay: String },
    AddClient,
    Revoke,
}

/// The signed part of an operation. Field order is the canonical encoding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Op {
    pub kind: OpKind,
    pub subject: PublicKey,
    pub name: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedOp {
    pub op: Op,
    pub signer: PublicKey,
    pub sig: Signature,
}

impl SignedOp {
    fn new(signer: &SecretKey, op: Op) -> SignedOp {
        let sig = signer.sign(&canonical(&op));
        SignedOp {
            op,
            signer: signer.public(),
            sig,
        }
    }

    fn verifies(&self) -> bool {
        self.signer.verify(&canonical(&self.op), &self.sig).is_ok()
    }

    fn key(&self) -> (Op, [u8; 32]) {
        (self.op.clone(), *self.signer.as_bytes())
    }
}

fn canonical(op: &Op) -> Vec<u8> {
    let mut v = b"dine fleet op v1\n".to_vec();
    v.extend(serde_json::to_vec(op).expect("serializes"));
    v
}

/// The relay every machine and device of the fleet uses, or none for
/// the default ones. Field order is the canonical encoding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RelaySetting {
    pub relay: Option<String>,
    pub at: u64,
}

/// A fleet relay setting signed by a machine. It lives beside the ops, not
/// among them, so an older dined that cannot read it still reads the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedRelay {
    pub setting: RelaySetting,
    pub signer: PublicKey,
    pub sig: Signature,
}

impl SignedRelay {
    fn new(signer: &SecretKey, setting: RelaySetting) -> SignedRelay {
        let sig = signer.sign(&relay_canonical(&setting));
        SignedRelay {
            setting,
            signer: signer.public(),
            sig,
        }
    }

    fn verifies(&self) -> bool {
        self.signer
            .verify(&relay_canonical(&self.setting), &self.sig)
            .is_ok()
    }
}

/// A machine's claim to be the fleet's control plane, signed by it. Like
/// relay settings it lives beside the ops, so an older dined still reads
/// the log (and ignores it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedClaim {
    pub at: u64,
    pub signer: PublicKey,
    pub sig: Signature,
}

impl SignedClaim {
    fn new(signer: &SecretKey, at: u64) -> SignedClaim {
        SignedClaim {
            at,
            signer: signer.public(),
            sig: signer.sign(&claim_canonical(at)),
        }
    }

    fn verifies(&self) -> bool {
        self.signer
            .verify(&claim_canonical(self.at), &self.sig)
            .is_ok()
    }
}

fn claim_canonical(at: u64) -> Vec<u8> {
    format!("dine fleet control plane v1\n{at}").into_bytes()
}

fn relay_canonical(s: &RelaySetting) -> Vec<u8> {
    let mut v = b"dine fleet relay v1\n".to_vec();
    v.extend(serde_json::to_vec(s).expect("serializes"));
    v
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Members {
    pub machines: BTreeMap<PublicKey, (String, String)>,
    pub clients: BTreeMap<PublicKey, String>,
}

impl Members {
    /// The machines with `first` at the front, so a client knows which
    /// machine answered.
    pub fn machines_from(&self, first: &PublicKey) -> Vec<(PublicKey, (String, String))> {
        let mut v: Vec<_> = self.machines.clone().into_iter().collect();
        v.sort_by_key(|(k, _)| k != first);
        v
    }
}

/// On disk and on the wire. Ops with bad signatures are dropped on load.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "FleetFile", into = "FleetFile")]
pub struct Fleet {
    genesis: SignedOp,
    ops: Vec<SignedOp>,
    relays: Vec<SignedRelay>,
    control_planes: Vec<SignedClaim>,
}

#[derive(Serialize, Deserialize)]
struct FleetFile {
    genesis: SignedOp,
    ops: Vec<SignedOp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    relays: Vec<SignedRelay>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    control_planes: Vec<SignedClaim>,
}

impl TryFrom<FleetFile> for Fleet {
    type Error = String;
    fn try_from(f: FleetFile) -> Result<Fleet, String> {
        let g = &f.genesis;
        if !g.verifies()
            || g.signer != g.op.subject
            || !matches!(g.op.kind, OpKind::AddMachine { .. })
        {
            return Err("bad genesis op".into());
        }
        let ops = f.ops.into_iter().filter(SignedOp::verifies).collect();
        let relays = f.relays.into_iter().filter(SignedRelay::verifies).collect();
        let control_planes = f
            .control_planes
            .into_iter()
            .filter(SignedClaim::verifies)
            .collect();
        Ok(Fleet {
            genesis: f.genesis,
            ops,
            relays,
            control_planes,
        })
    }
}

impl From<Fleet> for FleetFile {
    fn from(f: Fleet) -> FleetFile {
        FleetFile {
            genesis: f.genesis,
            ops: f.ops,
            relays: f.relays,
            control_planes: f.control_planes,
        }
    }
}

impl Fleet {
    pub fn genesis(machine: &SecretKey, name: &str, relay: &str, at: u64) -> Fleet {
        let op = Op {
            kind: OpKind::AddMachine {
                relay: relay.into(),
            },
            subject: machine.public(),
            name: name.into(),
            at,
        };
        Fleet {
            genesis: SignedOp::new(machine, op),
            ops: Vec::new(),
            relays: Vec::new(),
            control_planes: Vec::new(),
        }
    }

    pub fn from_json(s: &str) -> Result<Fleet, FleetError> {
        Ok(serde_json::from_str(s)?)
    }

    pub fn genesis_key(&self) -> PublicKey {
        self.genesis.signer
    }

    pub fn add_client(
        &mut self,
        signer: &SecretKey,
        client: PublicKey,
        name: &str,
        at: u64,
    ) -> Result<(), FleetError> {
        self.append(
            signer,
            Op {
                kind: OpKind::AddClient,
                subject: client,
                name: name.into(),
                at,
            },
        )
    }

    pub fn add_machine(
        &mut self,
        signer: &SecretKey,
        machine: PublicKey,
        name: &str,
        relay: &str,
        at: u64,
    ) -> Result<(), FleetError> {
        self.append(
            signer,
            Op {
                kind: OpKind::AddMachine {
                    relay: relay.into(),
                },
                subject: machine,
                name: name.into(),
                at,
            },
        )
    }

    pub fn revoke(
        &mut self,
        signer: &SecretKey,
        subject: PublicKey,
        at: u64,
    ) -> Result<(), FleetError> {
        if subject == self.genesis_key() {
            return Err(FleetError::Genesis);
        }
        self.append(
            signer,
            Op {
                kind: OpKind::Revoke,
                subject,
                name: String::new(),
                at,
            },
        )
    }

    /// The signing machine's new name. It is the add the machine signs for
    /// itself to move its relay, with its current relay, so every version
    /// of dine reads it. Names are unique in the fleet, ignoring case.
    pub fn rename(&mut self, me: &SecretKey, name: &str, at: u64) -> Result<String, FleetError> {
        let name = check_name(name)?.to_owned();
        let members = self.members();
        let Some((_, relay)) = members.machines.get(&me.public()) else {
            return Err(FleetError::NotMember);
        };
        if let Some((_, (taken, _))) = members
            .machines
            .iter()
            .find(|(k, (n, _))| **k != me.public() && n.to_lowercase() == name.to_lowercase())
        {
            return Err(FleetError::NameTaken(taken.clone()));
        }
        let relay = relay.clone();
        self.self_add(me, &name, &relay, at)?;
        Ok(name)
    }

    /// Records the signing machine's new relay under its current name.
    pub fn move_relay(&mut self, me: &SecretKey, relay: &str, at: u64) -> Result<(), FleetError> {
        let name = match self.members().machines.get(&me.public()) {
            Some((name, _)) => name.clone(),
            None => return Err(FleetError::NotMember),
        };
        self.self_add(me, &name, relay, at)
    }

    /// The add a machine signs for itself, dated after its own last one so
    /// it wins even within the same second.
    fn self_add(
        &mut self,
        me: &SecretKey,
        name: &str,
        relay: &str,
        at: u64,
    ) -> Result<(), FleetError> {
        let last = self
            .ops
            .iter()
            .chain([&self.genesis])
            .filter(|o| o.signer == me.public() && o.op.subject == me.public())
            .map(|o| o.op.at)
            .max()
            .unwrap_or(0);
        self.add_machine(me, me.public(), name, relay, at.max(last.saturating_add(1)))
    }

    /// Makes the signing machine the fleet's control plane: it holds the
    /// fleet's state, and every other machine asks it. Dated after every
    /// earlier claim, so it wins even within the same second.
    pub fn set_control_plane(&mut self, me: &SecretKey, at: u64) -> Result<(), FleetError> {
        if !self.is_machine(&me.public()) {
            return Err(FleetError::NotMember);
        }
        let last = self.control_planes.iter().map(|c| c.at).max();
        let at = last.map_or(at, |l| at.max(l.saturating_add(1)));
        self.control_planes.push(SignedClaim::new(me, at));
        Ok(())
    }

    /// The fleet's control plane: the latest machine that claimed it and is
    /// still a member, else the first machine.
    pub fn control_plane(&self) -> Option<PublicKey> {
        let ((machines, _), _) = self.evaluate();
        let claimed = self
            .control_planes
            .iter()
            .filter(|c| machines.contains(&c.signer))
            .max_by_key(|c| (c.at, *c.signer.as_bytes()))
            .map(|c| c.signer);
        claimed.or(Some(self.genesis_key()).filter(|g| machines.contains(g)))
    }

    /// Only machines sign fleet operations: devices never vouch for anyone.
    fn append(&mut self, signer: &SecretKey, op: Op) -> Result<(), FleetError> {
        let ((machines, _), revoked) = self.evaluate();
        if !machines.contains(&signer.public()) {
            return Err(FleetError::NotMember);
        }
        if op.kind != OpKind::Revoke && revoked.contains(&op.subject) {
            return Err(FleetError::Revoked);
        }
        self.ops.push(SignedOp::new(signer, op));
        Ok(())
    }

    /// Union of both logs. Both must start from the same genesis machine.
    pub fn merge(&mut self, other: &Fleet) -> Result<(), FleetError> {
        if other.genesis != self.genesis {
            return Err(FleetError::OtherFleet);
        }
        let have: BTreeSet<_> = self.ops.iter().map(SignedOp::key).collect();
        let new: Vec<SignedOp> = other
            .ops
            .iter()
            .filter(|o| !have.contains(&o.key()))
            .cloned()
            .collect();
        self.ops.extend(new);
        for r in &other.relays {
            if !self.relays.contains(r) {
                self.relays.push(r.clone());
            }
        }
        for c in &other.control_planes {
            if !self.control_planes.contains(c) {
                self.control_planes.push(c.clone());
            }
        }
        Ok(())
    }

    /// Points the whole fleet at `relay`, or back at the default relays
    /// with `None`. Dated after every earlier setting, so it wins.
    pub fn set_relay(
        &mut self,
        me: &SecretKey,
        relay: Option<&str>,
        at: u64,
    ) -> Result<(), FleetError> {
        if !self.is_machine(&me.public()) {
            return Err(FleetError::NotMember);
        }
        let last = self.relays.iter().map(|r| r.setting.at).max();
        let at = last.map_or(at, |l| at.max(l.saturating_add(1)));
        let setting = RelaySetting {
            relay: relay.map(str::to_owned),
            at,
        };
        self.relays.push(SignedRelay::new(me, setting));
        Ok(())
    }

    /// The fleet relay: the latest setting signed by a current machine.
    pub fn relay(&self) -> Option<String> {
        let machines = self.members().machines;
        self.relays
            .iter()
            .filter(|r| machines.contains_key(&r.signer))
            .max_by_key(|r| (r.setting.at, r.setting.relay.clone(), *r.signer.as_bytes()))
            .and_then(|r| r.setting.relay.clone())
    }

    fn adds(&self) -> Vec<&SignedOp> {
        self.ops
            .iter()
            .filter(|o| o.op.kind != OpKind::Revoke)
            .collect()
    }

    /// Current (machines, clients), and the set of revoked keys.
    fn evaluate(&self) -> (Keys, BTreeSet<PublicKey>) {
        let adds = self.adds();
        let genesis = self.genesis_key();
        let (ever_machines, _) = closure(genesis, &adds, &BTreeSet::new());
        let revoked: BTreeSet<PublicKey> = self
            .ops
            .iter()
            .filter(|o| {
                o.op.kind == OpKind::Revoke
                    && ever_machines.contains(&o.signer)
                    && o.op.subject != genesis
            })
            .map(|o| o.op.subject)
            .collect();
        (closure(genesis, &adds, &revoked), revoked)
    }

    pub fn members(&self) -> Members {
        let ((machines, clients), _) = self.evaluate();
        let mut m = Members::default();
        let mut adds: Vec<&SignedOp> = self
            .adds()
            .into_iter()
            .filter(|o| machines.contains(&o.signer))
            .collect();
        adds.sort_by(|a, b| (a.op.at, &a.op).cmp(&(b.op.at, &b.op)));
        let OpKind::AddMachine { relay } = &self.genesis.op.kind else {
            unreachable!("checked on load")
        };
        m.machines.insert(
            self.genesis_key(),
            (self.genesis.op.name.clone(), relay.clone()),
        );
        for o in &adds {
            match &o.op.kind {
                // The first add names a machine; after that only the machine
                // itself may move its relay, so no other member can pin it
                // somewhere wrong.
                OpKind::AddMachine { relay } if machines.contains(&o.op.subject) => {
                    let known = m.machines.contains_key(&o.op.subject);
                    if !known || o.signer == o.op.subject {
                        m.machines
                            .insert(o.op.subject, (o.op.name.clone(), relay.clone()));
                    }
                }
                // The earliest add of a client names it.
                OpKind::AddClient if clients.contains(&o.op.subject) => {
                    m.clients.entry(o.op.subject).or_insert(o.op.name.clone());
                }
                _ => {}
            }
        }
        m
    }

    pub fn is_client(&self, k: &PublicKey) -> bool {
        self.members().clients.contains_key(k)
    }

    pub fn is_machine(&self, k: &PublicKey) -> bool {
        self.members().machines.contains_key(k)
    }

    /// A current machine or device (a LAN gateway is a device). Revoked
    /// keys never are.
    pub fn is_member(&self, k: &PublicKey) -> bool {
        let m = self.members();
        m.machines.contains_key(k) || m.clients.contains_key(k)
    }

    /// Revoked keys stay revoked and can never be added again.
    pub fn is_revoked(&self, k: &PublicKey) -> bool {
        self.evaluate().1.contains(k)
    }

    /// Who loses access if `subject` is revoked: the key itself and every
    /// member that only it vouched for.
    pub fn would_drop(&self, subject: &PublicKey) -> Vec<PublicKey> {
        let ((m, c), mut revoked) = self.evaluate();
        revoked.insert(*subject);
        let (m2, c2) = closure(self.genesis_key(), &self.adds(), &revoked);
        let before: BTreeSet<PublicKey> = m.union(&c).copied().collect();
        let after: BTreeSet<PublicKey> = m2.union(&c2).copied().collect();
        let mut dropped: Vec<PublicKey> = before.difference(&after).copied().collect();
        dropped.sort_by_key(|k| (k != subject, self.first_added(k)));
        dropped
    }

    fn first_added(&self, k: &PublicKey) -> u64 {
        self.ops
            .iter()
            .filter(|o| &o.op.subject == k)
            .map(|o| o.op.at)
            .min()
            .unwrap_or(0)
    }
}

/// (machines, clients) reachable from `root` through adds signed by
/// unrevoked machines.
type Keys = (BTreeSet<PublicKey>, BTreeSet<PublicKey>);

fn closure(root: PublicKey, adds: &[&SignedOp], revoked: &BTreeSet<PublicKey>) -> Keys {
    let mut machines = BTreeSet::from([root]);
    let mut clients = BTreeSet::new();
    loop {
        let before = machines.len() + clients.len();
        for o in adds {
            if !machines.contains(&o.signer)
                || revoked.contains(&o.signer)
                || revoked.contains(&o.op.subject)
            {
                continue;
            }
            match o.op.kind {
                OpKind::AddMachine { .. } => machines.insert(o.op.subject),
                OpKind::AddClient => clients.insert(o.op.subject),
                OpKind::Revoke => false,
            };
        }
        if machines.len() + clients.len() == before {
            return (machines, clients);
        }
    }
}
