//! The SSH broker: a sandbox names a destination and a command, and dined
//! makes the SSH connection itself with the key it holds, so neither the
//! key, a signature nor the session's keys ever reach the sandbox. Driven
//! against a real sshd.
use crate::sshd;

use dine::ssh_broker::{Broker, Invocation, route, scan};
use dine::ssh_key::PrivateKey;
use dine::vault::{Credential, SSH_ENV, SshKey};
use dine_proto::ssh::KnownHost;
use sshd::{Sshd, me};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn key_cred(name: &str, key: &PrivateKey, hosts: &[String], known: Vec<KnownHost>) -> Credential {
    Credential {
        name: name.into(),
        env: SSH_ENV.into(),
        value: key.to_value(),
        ssh: Some(SshKey {
            label: name.into(),
            public: key.public_line(""),
            hosts: hosts.to_vec(),
            known_hosts: known,
        }),
        ..Default::default()
    }
}

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dine-broker-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn only_a_destination_and_a_command_pass_never_options_that_run_things() {
    let i = Invocation::parse(&args(&[
        "-p",
        "2222",
        "git@git.example.org",
        "git-upload-pack",
        "'r.git'",
    ]))
    .unwrap();
    assert_eq!(i.user.as_deref(), Some("git"));
    assert_eq!(i.host, "git.example.org");
    assert_eq!(i.port, Some(2222));
    assert_eq!(i.command, ["git-upload-pack", "'r.git'"]);
    assert!(!i.tty);
    // What git itself passes is taken.
    let i = Invocation::parse(&args(&[
        "-o",
        "SendEnv=GIT_PROTOCOL",
        "-T",
        "h.example.com",
        "ls",
    ]))
    .unwrap();
    assert_eq!(i.host, "h.example.com");
    let i = Invocation::parse(&args(&["-t", "-l", "root", "10.0.0.5"])).unwrap();
    assert!(i.tty && i.command.is_empty() && i.user.as_deref() == Some("root"));
    for bad in [
        &["-o", "ProxyCommand=sh -c id", "h.example.com"][..],
        &["-oProxyCommand=id", "h.example.com"],
        &["-F", "/tmp/cfg", "h.example.com"],
        &["-L", "8080:localhost:80", "h.example.com"],
        &["-R", "9000:localhost:22", "h.example.com"],
        &["-D", "1080", "h.example.com"],
        &["-J", "jump.example.com", "h.example.com"],
        &["-A", "h.example.com"],
        &["-i", "/tmp/key", "h.example.com"],
        &["-W", "x:22", "h.example.com"],
        &["-p", "22"],
        &["-oProxyCommand=id"],
        &["-- -oProxyCommand=id"],
        &["h.example.com;id"],
    ] {
        assert!(Invocation::parse(&args(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn a_login_goes_with_the_key_whose_hosts_name_it() {
    let k = PrivateKey::generate();
    let keys = vec![
        key_cred(
            "lab",
            &k,
            &["git@10.0.0.0/24".into(), "nas.example.com:2222".into()],
            vec![],
        ),
        key_cred("gitea", &k, &["git@git.example.org".into()], vec![]),
    ];
    let t = route(
        &Invocation::parse(&args(&["git@git.example.org", "x"])).unwrap(),
        &keys,
    )
    .unwrap();
    assert_eq!(
        (t.credential.as_str(), t.user.as_str(), t.port),
        ("gitea", "git", 22)
    );
    // No user given: the host's own user.
    let t = route(&Invocation::parse(&args(&["10.0.0.9"])).unwrap(), &keys).unwrap();
    assert_eq!((t.credential.as_str(), t.user.as_str()), ("lab", "git"));
    let e = route(
        &Invocation::parse(&args(&["root@10.0.0.9"])).unwrap(),
        &keys,
    )
    .unwrap_err();
    assert!(
        e.contains("no SSH key") && e.contains("root@10.0.0.9"),
        "{e}"
    );
    assert!(
        route(
            &Invocation::parse(&args(&["nas.example.com"])).unwrap(),
            &keys
        )
        .is_err()
    );
    let e = route(
        &Invocation::parse(&args(&["-p", "2222", "nas.example.com"])).unwrap(),
        &keys,
    )
    .unwrap_err();
    assert!(e.contains("user"), "{e}");
}

#[tokio::test]
async fn dined_logs_in_with_the_pinned_host_key_and_relays_the_commands_bytes() {
    let d = dir("run");
    let key = PrivateKey::generate();
    let s = Sshd::start(&d.join("sshd"), &key.public_line("t"));
    // First use pins what the host says from this machine.
    let pinned = scan("127.0.0.1", s.port).await.unwrap();
    assert_eq!(pinned, std::slice::from_ref(&s.host_key));
    let known = vec![KnownHost {
        host: "127.0.0.1".into(),
        port: s.port,
        key: pinned[0].clone(),
        ..Default::default()
    }];
    let cred = key_cred(
        "lab",
        &key,
        &[format!("127.0.0.1:{}", s.port)],
        known.clone(),
    );
    let broker = Broker::new(d.join("run"));
    let inv = Invocation::parse(&args(&[
        "-p",
        &s.port.to_string(),
        &format!("{}@127.0.0.1", me()),
        "tr",
        "a-z",
        "A-Z",
    ]))
    .unwrap();
    let target = route(&inv, std::slice::from_ref(&cred)).unwrap();
    let mut session = broker.start(&target, &cred, &inv).await.unwrap();
    let mut stdin = session.stdin.take().unwrap();
    stdin.write_all(b"hello\n").await.unwrap();
    drop(stdin);
    let mut out = String::new();
    session
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .await
        .unwrap();
    let used = session.wait().await.unwrap();
    assert_eq!(out, "HELLO\n", "{}", s.log());
    assert_eq!(used.code, 0);
    assert_eq!(used.refused, None);
    // Nothing of the session is left on disk.
    assert_eq!(std::fs::read_dir(d.join("run")).unwrap().count(), 0);

    // The host's key changed: dined refuses, as strict checking does.
    drop(s);
    let s2 = Sshd::start(&d.join("sshd2"), &key.public_line("t"));
    let mut known2 = known.clone();
    known2[0].port = s2.port;
    let cred = key_cred("lab", &key, &[format!("127.0.0.1:{}", s2.port)], known2);
    let inv = Invocation::parse(&args(&[
        "-p",
        &s2.port.to_string(),
        &format!("{}@127.0.0.1", me()),
        "true",
    ]))
    .unwrap();
    let target = route(&inv, std::slice::from_ref(&cred)).unwrap();
    let session = broker.start(&target, &cred, &inv).await.unwrap();
    let used = session.wait().await.unwrap();
    assert_ne!(used.code, 0);
}
