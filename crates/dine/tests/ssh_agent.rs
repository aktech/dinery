//! dined's SSH agent, driven by OpenSSH's own ssh against a real sshd:
//! it signs a login only to a pinned host key of one of the key's hosts,
//! as one of its users, and nothing that is not a login bound to a session.
use crate::sshd;

use dine::ssh_agent::{Grant, Session, Use, answer};
use dine::ssh_key::PrivateKey;
use dine_proto::ssh::KnownHost;
use sshd::{Sshd, me, ssh};
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

type Grants = Arc<Mutex<Vec<Grant>>>;

/// Serves the agent protocol on `sock` with whatever `grants` hold at
/// each message, recording every use.
fn serve(sock: &Path, grants: Grants) -> Arc<Mutex<Vec<Use>>> {
    let _ = std::fs::remove_file(sock);
    let l = UnixListener::bind(sock).unwrap();
    let uses: Arc<Mutex<Vec<Use>>> = Arc::default();
    let u = uses.clone();
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let (grants, uses) = (grants.clone(), u.clone());
            std::thread::spawn(move || {
                let mut c = c;
                let mut s = Session::default();
                loop {
                    let mut len = [0u8; 4];
                    if c.read_exact(&mut len).is_err() {
                        return;
                    }
                    let mut msg = vec![0u8; u32::from_be_bytes(len) as usize];
                    if c.read_exact(&mut msg).is_err() {
                        return;
                    }
                    let (reply, used) = answer(&mut s, &grants.lock().unwrap(), &msg);
                    if let Some(used) = used {
                        uses.lock().unwrap().push(used);
                    }
                    let mut out = (reply.len() as u32).to_be_bytes().to_vec();
                    out.extend(reply);
                    if c.write_all(&out).is_err() {
                        return;
                    }
                }
            });
        }
    });
    uses
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dine-agent-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn pinned(s: &Sshd) -> KnownHost {
    KnownHost {
        host: "127.0.0.1".into(),
        port: s.port,
        key: s.host_key.clone(),
        ..Default::default()
    }
}

fn grant(key: &PrivateKey, hosts: &[String], known: Vec<KnownHost>) -> Grant {
    Grant {
        credential: "ssh-lab".into(),
        key: PrivateKey::from_value(&key.to_value()).unwrap(),
        hosts: hosts.iter().map(|h| h.parse().unwrap()).collect(),
        known_hosts: known,
    }
}

#[test]
fn a_login_to_a_pinned_host_of_the_key_is_signed_and_nothing_else() {
    let d = dir("logins");
    let key = PrivateKey::generate();
    let a = Sshd::start(&d.join("a"), &key.public_line("test"));
    let b = Sshd::start(&d.join("b"), &key.public_line("test"));
    // The sandbox's ssh trusts both hosts, as a sandbox could claim to.
    let kh = d.join("known_hosts");
    std::fs::write(
        &kh,
        format!("{}\n{}\n", a.known_hosts_line(), b.known_hosts_line()),
    )
    .unwrap();
    let sock = d.join("agent.sock");
    let host_a = format!("127.0.0.1:{}", a.port);
    let grants: Grants = Arc::new(Mutex::new(vec![grant(
        &key,
        std::slice::from_ref(&host_a),
        vec![pinned(&a)],
    )]));
    let uses = serve(&sock, grants.clone());

    let (ok, out) = ssh(&sock, &kh, &me(), a.port);
    assert!(ok, "login to the key's host failed: {out}\n{}", a.log());
    let u = uses.lock().unwrap().last().cloned().unwrap();
    assert_eq!(u.refused, None);
    assert_eq!(u.credential, "ssh-lab");
    assert_eq!(u.host.as_deref(), Some("127.0.0.1"));
    assert_eq!(u.port, Some(a.port));
    assert_eq!(u.user.as_deref(), Some(me().as_str()));

    // b's host key is pinned nowhere: refused, though the sandbox trusts it.
    let (ok, out) = ssh(&sock, &kh, &me(), b.port);
    assert!(!ok, "{out}");
    assert!(out.contains("Permission denied"), "{out}");
    let u = uses.lock().unwrap().last().cloned().unwrap();
    assert!(
        u.refused
            .as_deref()
            .unwrap()
            .contains("not a pinned host key"),
        "{u:?}"
    );

    // Pinned but not one of the key's hosts: refused.
    grants.lock().unwrap()[0].known_hosts.push(pinned(&b));
    let (ok, _) = ssh(&sock, &kh, &me(), b.port);
    assert!(!ok);
    let u = uses.lock().unwrap().last().cloned().unwrap();
    assert!(
        u.refused.as_deref().unwrap().contains("not one of"),
        "{u:?}"
    );

    // Another user than the key's hosts name: refused.
    grants.lock().unwrap()[0].hosts = vec![format!("root@{host_a}").parse().unwrap()];
    let (ok, _) = ssh(&sock, &kh, &me(), a.port);
    assert!(!ok);

    // The grant gone: the next login gets nothing.
    grants.lock().unwrap()[0].hosts = vec![host_a.parse().unwrap()];
    assert!(ssh(&sock, &kh, &me(), a.port).0);
    grants.lock().unwrap().clear();
    let (ok, _) = ssh(&sock, &kh, &me(), a.port);
    assert!(!ok);
}

#[test]
fn the_agent_lists_its_keys_and_signs_nothing_but_bound_logins() {
    let d = dir("list");
    let key = PrivateKey::generate();
    let sock = d.join("agent.sock");
    let grants: Grants = Arc::new(Mutex::new(vec![grant(
        &key,
        &["h.example.com".into()],
        vec![],
    )]));
    serve(&sock, grants);
    let out = std::process::Command::new("ssh-add")
        .arg("-L")
        .env("SSH_AUTH_SOCK", &sock)
        .output()
        .unwrap();
    let listed = String::from_utf8(out.stdout).unwrap();
    assert!(listed.starts_with(&key.public_line("")), "{listed}");

    // ssh-keygen -Y sign asks the agent to sign a file: no session, refused.
    let pubf = d.join("k.pub");
    std::fs::write(&pubf, key.public_line("")).unwrap();
    let data = d.join("data");
    std::fs::write(&data, "x").unwrap();
    let st = std::process::Command::new("ssh-keygen")
        .args(["-Y", "sign", "-n", "file", "-f"])
        .arg(&pubf)
        .arg(&data)
        .env("SSH_AUTH_SOCK", &sock)
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(!st.success());
    // Keys cannot be removed through it.
    {
        let st = std::process::Command::new("ssh-add")
            .arg("-D")
            .env("SSH_AUTH_SOCK", &sock)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!st.success());
    }
}
