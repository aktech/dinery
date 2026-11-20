//! Letting a new device into the fleet without a terminal (docs/pairing.md),
//! the RFC 8628 way (`crate::handoff_auth`): the device asks on the pair
//! ALPN and shows a code, on its own (`PairStart`) or having scanned a
//! one-time code from "Add a device" (`PairRedeem`); someone signed in sees
//! that device and code (`PairLookup` after typing it, `PairInviteStatus`
//! after showing the QR code) and approves (`PairDecide`). Nothing ever
//! asks a person unprompted. The device is then added as `dine device add`
//! adds it, every owner hears of it, and when a device approved it, it
//! leaves the fleet when that device does (`crate::paired`).

use super::Daemon;
use crate::authz::Principal;
use crate::handoff_auth::{Pairing, Poll, Who};
use crate::notify::Audience;
use dine_proto::notify::EventKind;
use dine_proto::{PairingInfo, Response};
use iroh::PublicKey;
use std::sync::Arc;

tokio::task_local! {
    /// The device that passed on the request being answered for a listed
    /// person (`AsUser`): the LAN gateway, or any device. A device let in
    /// that way leaves the fleet with it.
    pub(crate) static VOUCHED_BY: Option<PublicKey>;
}

/// The device whose say lets a device in: the asking device, or the one
/// that passed on a person's request. None for the owner at the machine.
fn approving_device(p: &Principal) -> Option<PublicKey> {
    match p {
        Principal::Client(k) => Some(*k),
        _ => VOUCHED_BY.try_with(|v| *v).ok().flatten(),
    }
}

/// Who let a device in: for the log, the notice and the guess limiter.
fn approver(p: &Principal) -> anyhow::Result<Who> {
    Ok(Who::Person(match p {
        Principal::Owner => "the owner at the machine".into(),
        Principal::Client(k) => format!("device {k}"),
        Principal::User { email, .. } => email.clone(),
        _ => anyhow::bail!("not allowed"),
    }))
}

fn newcomer(p: &Principal) -> anyhow::Result<PublicKey> {
    match p {
        Principal::Pairing(k) => Ok(*k),
        _ => anyhow::bail!("this is asked on the pair ALPN only"),
    }
}

fn info(w: Pairing) -> PairingInfo {
    PairingInfo {
        name: w.name,
        key: w.key,
        user_code: w.user_code,
        age_secs: w.age_ms / 1000,
        expires_secs: w.expires_in_ms / 1000,
    }
}

impl Daemon {
    fn pair_miss(&self) -> anyhow::Result<()> {
        let ok = self
            .handoff
            .pair_misses
            .lock()
            .unwrap()
            .allow((), super::now_ms());
        anyhow::ensure!(ok, "too many unknown codes: wait a minute");
        Ok(())
    }

    /// `PairStart`, and `PairRedeem` with the scanned `invite`.
    pub(super) fn pair_start(
        &self,
        p: &Principal,
        name: &str,
        invite: Option<&str>,
    ) -> anyhow::Result<Response> {
        let key = newcomer(p)?;
        let ok = self
            .handoff
            .pair_starts
            .lock()
            .unwrap()
            .allow((), super::now_ms());
        anyhow::ensure!(ok, "too many devices are asking to sign in: wait a minute");
        let ask = crate::handoff_auth::DeviceAsk {
            key: key.to_string(),
            name: name.to_owned(),
        };
        let started = self
            .handoff
            .codes
            .lock()
            .unwrap()
            .start_device(ask, invite, super::now_ms());
        let s = match started {
            Ok(s) => s,
            Err(e) => {
                if invite.is_some() {
                    self.pair_miss()?;
                }
                anyhow::bail!(e)
            }
        };
        tracing::info!("pairing: device {key} asks to sign in");
        Ok(Response::PairStarted {
            device_code: s.device_code,
            user_code: s.user_code,
            expires_secs: s.expires_in,
            interval_secs: s.interval,
        })
    }

    /// `PairPoll`.
    pub(super) fn pair_poll(&self, device_code: &str) -> anyhow::Result<Response> {
        let poll = self
            .handoff
            .codes
            .lock()
            .unwrap()
            .poll(device_code, super::now_ms());
        if poll == Poll::Invalid {
            self.pair_miss()?;
        }
        let status = match poll {
            Poll::Admitted => "admitted",
            other => other.error().unwrap_or("invalid_grant"),
        };
        Ok(Response::PairStatus {
            status: status.into(),
        })
    }

    /// `PairLookup`: a typed code. Codes that fit no device count against
    /// the person, so nobody can try them until one fits.
    pub(super) fn pair_lookup(&self, p: &Principal, code: &str) -> anyhow::Result<Response> {
        let who = approver(p)?;
        let found = self
            .handoff
            .codes
            .lock()
            .unwrap()
            .device_waiting(code, super::now_ms());
        let Some(w) = found else {
            self.guessed(&who)?;
            anyhow::bail!("no device is waiting with that code: check it, or it may have expired");
        };
        Ok(Response::Pairing { pairing: info(w) })
    }

    /// `PairDecide`.
    pub(super) async fn pair_decide(
        self: &Arc<Self>,
        p: &Principal,
        code: &str,
        approve: bool,
    ) -> anyhow::Result<Response> {
        let who = approver(p)?;
        let now = super::now_ms();
        if !approve {
            let denied = self.handoff.codes.lock().unwrap().deny_device(code, now);
            if let Err(e) = denied {
                self.guessed(&who)?;
                anyhow::bail!(e);
            }
            return Ok(Response::Ok);
        }
        let approved = self.handoff.codes.lock().unwrap().approve_device(code, now);
        let ask = match approved {
            Ok(a) => a,
            Err(e) => {
                self.guessed(&who)?;
                anyhow::bail!(e);
            }
        };
        // Recorded before the key is added, so an approver revoked meanwhile
        // takes it along; a key never added is forgotten later.
        let device: Option<PublicKey> = ask.key.parse().ok();
        if let (Some(device), Some(by)) = (device, approving_device(p)) {
            self.change_paired_by(|r| r.record(device, by));
        }
        let added = self.admit_device(&ask.key, &ask.name).await;
        self.handoff
            .codes
            .lock()
            .unwrap()
            .device_added(code, added.is_ok(), super::now_ms());
        added?;
        // The approver may have left while the key was added.
        self.revoke_orphans();
        self.paired(&ask.key, &ask.name, p, &who);
        Ok(Response::Ok)
    }

    /// `PairInvite`.
    pub(super) fn pair_invite(&self, p: &Principal) -> anyhow::Result<Response> {
        let who = approver(p)?;
        let token = self
            .handoff
            .codes
            .lock()
            .unwrap()
            .invite(who, super::now_ms())
            .map_err(anyhow::Error::msg)?;
        Ok(Response::PairInvited {
            token,
            expires_secs: crate::handoff_auth::INVITE_TTL_MS / 1000,
        })
    }

    /// `PairInviteStatus`.
    pub(super) fn pair_invite_status(
        &self,
        p: &Principal,
        token: &str,
    ) -> anyhow::Result<Response> {
        let who = approver(p)?;
        let found = self
            .handoff
            .codes
            .lock()
            .unwrap()
            .invited(token, super::now_ms());
        let Some(waiting) = found else {
            self.guessed(&who)?;
            anyhow::bail!("that code to add a device has expired: show a new one");
        };
        Ok(Response::PairInviteStatus {
            pairing: waiting.map(info),
        })
    }

    /// A device was let in: tell every owner who did it, and through which device.
    fn paired(&self, key: &str, name: &str, p: &Principal, who: &Who) {
        let by = match who {
            Who::Person(w) => w.clone(),
            Who::Anyone => "someone".into(),
        };
        tracing::info!("pairing: {by} let device {key} ({name}) in");
        let device_name = approving_device(p).map(|k| {
            let members = self.fleet.lock().unwrap().members();
            members
                .clients
                .get(&k)
                .cloned()
                .unwrap_or_else(|| k.to_string()[..10].to_owned())
        });
        let by_text = match (p, device_name) {
            (Principal::Client(_), Some(d)) => format!("the device {d}"),
            (_, Some(d)) => format!("{by}, through the device {d}"),
            _ => by.clone(),
        };
        let n = self.notice_now(
            format!("device-added:{key}"),
            EventKind::DeviceAdded,
            name.to_owned(),
            format!(
                "{name} (key {}…) was let into your fleet by {by_text}, on {}. Not you? Sign it out in Profile, Devices.",
                &key[..key.len().min(10)],
                self.name()
            ),
            "/profile".into(),
        );
        self.notice(n, Audience::Owners);
    }

    /// Revokes devices whose approver left the fleet, down the chain.
    pub(super) fn revoke_orphans(&self) {
        loop {
            let orphans = {
                let members = self.fleet.lock().unwrap().members();
                let member = |k: &PublicKey| {
                    members.clients.contains_key(k) || members.machines.contains_key(k)
                };
                self.paired_by.lock().unwrap().orphans(member)
            };
            if orphans.is_empty() {
                break;
            }
            for device in orphans {
                let revoked =
                    self.fleet
                        .lock()
                        .unwrap()
                        .revoke(&self.identity, device, super::now());
                match revoked {
                    Ok(()) => tracing::warn!(
                        "pairing: revoked device {device}: the device that let it in left the fleet"
                    ),
                    Err(e) => {
                        tracing::error!("revoking device {device} after its approver: {e}");
                        return;
                    }
                }
            }
            if let Err(e) = self.save_fleet() {
                tracing::error!("saving the fleet after revoking paired devices: {e}");
                return;
            }
        }
        let members = self.fleet.lock().unwrap().members();
        self.change_paired_by(|r| {
            r.forget_gone(|k| members.clients.contains_key(k) || members.machines.contains_key(k))
        });
    }

    /// Changes who approved which device, and saves it.
    fn change_paired_by(&self, change: impl FnOnce(&mut crate::paired::PairedBy)) {
        let mut record = self.paired_by.lock().unwrap();
        change(&mut record);
        if let Err(e) = crate::fsutil::write_private(&self.paired_by_path, &record.to_json()) {
            tracing::error!("saving which device let which device in: {e}");
        }
    }
}
