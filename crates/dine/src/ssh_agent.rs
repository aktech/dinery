//! The SSH agent dined serves to the OpenSSH `ssh` it runs on the host for
//! a brokered login (`ssh_broker`), never to a sandbox
//! (draft-miller-ssh-agent). It lists the login's key and signs one thing
//! only: an SSH login (a `publickey` user-auth request) bound to a session
//! with a host whose host key is pinned for one of the key's hosts, as a
//! user those hosts allow. dined already chose that host, so this is a
//! second check that does not trust the ssh process either.
//!
//! The binding is OpenSSH's `session-bind@openssh.com` extension (OpenSSH
//! 8.9 and later), the same one `ssh-add -h` destination constraints use:
//! before authenticating, ssh sends the server's host key, the session id
//! and the server's signature of that id. The signature is checked here, so
//! a sandbox cannot claim a host it is not talking to: the session id is the
//! key exchange's hash, which no other server can sign for that host key.
//! A login's data starts with the session id, which must be the bound one.
//!
//! Limits: an ssh older than 8.9, or anything else that signs without a
//! binding, gets nothing; an agent forwarded onward (`ssh -A`) signs
//! nothing there; only Ed25519 and ECDSA P-256 host keys are checked.

use crate::ssh_key::{PrivateKey, Reader, parse_public_line, public_line_of, put_str, verify};
use dine_proto::ssh::{KnownHost, SshHost};

const FAILURE: u8 = 5;
const SUCCESS: u8 = 6;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const EXTENSION: u8 = 27;
const USERAUTH_REQUEST: u8 = 50;
/// The most bindings one connection keeps, as OpenSSH's agent.
const MAX_BINDS: usize = 16;

/// One SSH key granted to the sandbox, as it is now.
pub struct Grant {
    /// The credential's vault name.
    pub credential: String,
    pub key: PrivateKey,
    pub hosts: Vec<SshHost>,
    pub known_hosts: Vec<KnownHost>,
}

/// One agent connection's bindings.
#[derive(Default)]
pub struct Session {
    binds: Vec<Bind>,
    forwarded: bool,
}

struct Bind {
    host_key: Vec<u8>,
    session_id: Vec<u8>,
}

/// One signature asked for: made, or refused and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub credential: String,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub refused: Option<String>,
}

/// Answers one agent message (without its length) with `grants` as they
/// are now. Returns the reply, and the signature asked for if it was one.
pub fn answer(s: &mut Session, grants: &[Grant], msg: &[u8]) -> (Vec<u8>, Option<Use>) {
    let mut r = Reader(msg);
    match r.u8() {
        Some(REQUEST_IDENTITIES) => {
            let mut out = vec![IDENTITIES_ANSWER];
            out.extend((grants.len() as u32).to_be_bytes());
            for g in grants {
                put_str(&mut out, &g.key.public_blob());
                put_str(&mut out, g.credential.as_bytes());
            }
            (out, None)
        }
        Some(EXTENSION) => (vec![bind(s, &mut r).unwrap_or(FAILURE)], None),
        Some(SIGN_REQUEST) => {
            let (Some(blob), Some(data)) = (r.string(), r.string()) else {
                return (vec![FAILURE], None);
            };
            let Some(g) = grants.iter().find(|g| g.key.public_blob() == blob) else {
                return (vec![FAILURE], None);
            };
            let mut used = Use {
                credential: g.credential.clone(),
                host: None,
                port: None,
                user: None,
                refused: None,
            };
            match check(s, g, data, &mut used) {
                Ok(()) => {
                    let mut out = vec![SIGN_RESPONSE];
                    put_str(&mut out, &g.key.sign(data));
                    (out, Some(used))
                }
                Err(why) => {
                    used.refused = Some(why);
                    (vec![FAILURE], Some(used))
                }
            }
        }
        // Adding, removing, locking: never through this agent.
        _ => (vec![FAILURE], None),
    }
}

/// Records a `session-bind@openssh.com` whose host signature checks out.
fn bind(s: &mut Session, r: &mut Reader) -> Option<u8> {
    if r.string()? != b"session-bind@openssh.com" {
        return None;
    }
    let (host_key, session_id, sig) = (r.string()?, r.string()?, r.string()?);
    let forwarding = r.u8()? != 0;
    if !r.is_empty() || !verify(host_key, sig, session_id) {
        return None;
    }
    if s.binds.iter().any(|b| b.session_id == session_id) || s.binds.len() >= MAX_BINDS {
        return None;
    }
    s.forwarded |= forwarding;
    s.binds.push(Bind {
        host_key: host_key.to_vec(),
        session_id: session_id.to_vec(),
    });
    Some(SUCCESS)
}

fn check(s: &Session, g: &Grant, data: &[u8], used: &mut Use) -> Result<(), String> {
    let name = &g.credential;
    let mut r = Reader(data);
    let not_login = || format!("{name}: only SSH logins are signed, and this is not one");
    let sid = r.string().ok_or_else(not_login)?;
    if r.u8() != Some(USERAUTH_REQUEST) {
        return Err(not_login());
    }
    let user = r.string().ok_or_else(not_login)?;
    let (service, method) = (r.string(), r.string());
    let (Some(b"ssh-connection"), Some(method)) = (service, method) else {
        return Err(not_login());
    };
    if r.u8() != Some(1) || r.string().is_none() || r.string() != Some(&g.key.public_blob()[..]) {
        return Err(not_login());
    }
    let user = String::from_utf8(user.to_vec()).map_err(|_| not_login())?;
    used.user = Some(user.clone());
    let bound = s
        .binds
        .last()
        .filter(|b| b.session_id == sid)
        .ok_or_else(|| {
            format!("{name}: the login is not bound to its session (ssh 8.9 or later binds it)")
        })?;
    match method {
        b"publickey" if r.is_empty() => {}
        b"publickey-hostbound-v00@openssh.com"
            if r.string() == Some(&bound.host_key[..]) && r.is_empty() => {}
        _ => return Err(not_login()),
    }
    if s.forwarded {
        return Err(format!("{name}: an agent forwarded onward signs nothing"));
    }
    let line = public_line_of(&bound.host_key).unwrap_or_default();
    let pinned: Vec<&KnownHost> = g
        .known_hosts
        .iter()
        .filter(|k| parse_public_line(&k.key).is_some_and(|b| b == bound.host_key))
        .collect();
    let Some(first) = pinned.first() else {
        return Err(format!(
            "{name}: {line} is not a pinned host key of this key's hosts"
        ));
    };
    used.host = Some(first.host.clone());
    used.port = Some(first.port);
    let allowed = pinned
        .iter()
        .find(|k| g.hosts.iter().any(|h| h.matches(&user, &k.host, k.port)));
    match allowed {
        Some(k) => {
            used.host = Some(k.host.clone());
            used.port = Some(k.port);
            Ok(())
        }
        None => Err(format!(
            "{name}: {user}@{} is not one of its hosts",
            first.host
        )),
    }
}
