//! SSH keys through a real dined and `dine ssh-key`: made or imported (a
//! passphrase asked once), kept sealed on the control plane, listed with
//! their public key, hosts and tags, and removed.

use crate::common;
use common::fake::World;
use dine::ssh_key::PrivateKey;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::Path;
use std::process::Command;

async fn ssh_keys(w: &World) -> Vec<CredentialInfo> {
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => credentials
            .into_iter()
            .filter(|c| c.ssh.is_some())
            .collect(),
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

/// Whether any file under `dir` holds `needle`.
fn anywhere(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            anywhere(&p, needle)
        } else {
            std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
        }
    })
}

fn ok(o: &std::process::Output) -> String {
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[tokio::test]
async fn a_made_key_shows_its_public_key_and_hosts_and_the_private_key_never_leaves() {
    let w = World::start();
    let out = ok(&w.d.cli(&[
        "ssh-key",
        "gen",
        "lab",
        "--label",
        "Lab",
        "--host",
        "lab.example.com",
        "--host",
        "git@10.0.0.0/24",
    ]));
    let line = out.lines().find(|l| l.starts_with("ssh-ed25519 ")).unwrap();
    let keys = ssh_keys(&w).await;
    assert_eq!(keys.len(), 1);
    let k = &keys[0];
    assert_eq!(k.name, "lab");
    let s = k.ssh.as_ref().unwrap();
    assert_eq!(s.label, "Lab");
    assert_eq!(s.public, line);
    assert!(s.public.ends_with(" Lab"));
    assert!(s.fingerprint.starts_with("SHA256:"));
    assert_eq!(s.hosts, ["lab.example.com", "git@10.0.0.0/24"]);
    // An SSH key is never anyone's default and goes to no HTTP host.
    assert!(!k.grant_by_default && k.hosts.is_empty());

    // Hosts replaced as a whole, checked.
    ok(&w
        .d
        .cli(&["ssh-key", "hosts", "lab", "root@nas.example.com:2222"]));
    assert_eq!(
        ssh_keys(&w).await[0].ssh.as_ref().unwrap().hosts,
        ["root@nas.example.com:2222"]
    );
    let bad = w.d.run(&["ssh-key", "hosts", "lab", "nas"], "");
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("not an SSH host"));

    // Tags like any credential.
    let r =
        w.d.request(Request::CredTags {
            name: "lab".into(),
            tags: vec!["lab".into()],
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
    assert_eq!(ssh_keys(&w).await[0].tags, ["lab"]);

    let ls = ok(&w.d.cli(&["ssh-key", "ls"]));
    assert!(
        ls.contains("Lab")
            && ls.contains(&dine_proto::masked(&s.fingerprint))
            && !ls.contains(&s.fingerprint)
            && ls.contains("root@nas.example.com:2222"),
        "{ls}"
    );

    ok(&w.d.cli(&["ssh-key", "rm", "lab"]));
    assert!(ssh_keys(&w).await.is_empty());
}

#[tokio::test]
async fn an_imported_key_is_opened_with_its_passphrase_and_kept_sealed() {
    let w = World::start();
    let dir = w.d.home.join("keys");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("id_ed25519");
    assert!(
        Command::new("ssh-keygen")
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "correct horse",
                "-C",
                "alice@example.com",
                "-f"
            ])
            .arg(&file)
            .status()
            .unwrap()
            .success()
    );
    let text = std::fs::read_to_string(&file).unwrap();
    let file = file.display().to_string();

    let wrong = w.d.run(
        &[
            "ssh-key",
            "add",
            "work",
            "--file",
            &file,
            "--host",
            "git.example.org",
        ],
        "wrong\n",
    );
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("passphrase does not open"));
    assert!(ssh_keys(&w).await.is_empty());

    ok(&w.d.run(
        &[
            "ssh-key",
            "add",
            "work",
            "--file",
            &file,
            "--host",
            "git.example.org",
        ],
        "correct horse\n",
    ));
    let k = PrivateKey::from_openssh(&text, Some("correct horse")).unwrap();
    let keys = ssh_keys(&w).await;
    let s = keys[0].ssh.as_ref().unwrap();
    assert_eq!(s.fingerprint, k.fingerprint());
    assert_eq!(s.label, "alice@example.com");

    // Neither the private key nor its passphrase is in any file dined keeps.
    let value = k.to_value();
    let seed = data_encoding::BASE64
        .decode(value.strip_prefix("ed25519:").unwrap().as_bytes())
        .unwrap();
    let data = w.d.home.join("data");
    assert!(!anywhere(&data, &seed));
    assert!(!anywhere(&data, value.as_bytes()));
    assert!(!anywhere(&data, b"correct horse"));
    assert!(!w.d.log().contains("correct horse"));
}

#[tokio::test]
async fn a_pasted_host_key_is_pinned_once_and_only_unpinning_replaces_it() {
    let w = World::start();
    ok(&w
        .d
        .cli(&["ssh-key", "gen", "lab", "--host", "nas.example.com:2222"]));
    let first = PrivateKey::generate().public_line("");
    let second = PrivateKey::generate().public_line("");
    let pinned = |keys: &[CredentialInfo]| keys[0].ssh.as_ref().unwrap().known_hosts.clone();
    ok(&w.d.cli(&[
        "ssh-key",
        "pin",
        "lab",
        "nas.example.com:2222",
        "--key",
        &first,
    ]));
    let k = pinned(&ssh_keys(&w).await);
    assert_eq!(
        (k.len(), k[0].host.as_str(), k[0].port, k[0].key.as_str()),
        (1, "nas.example.com", 2222, first.as_str())
    );
    assert_eq!(k[0].from, None);
    // Pinned already: a different key does not replace it.
    let again = w.d.run(
        &[
            "ssh-key",
            "pin",
            "lab",
            "nas.example.com:2222",
            "--key",
            &second,
        ],
        "",
    );
    assert!(
        String::from_utf8_lossy(&again.stderr).contains("unpin"),
        "{again:?}"
    );
    assert_eq!(pinned(&ssh_keys(&w).await)[0].key, first);
    ok(&w
        .d
        .cli(&["ssh-key", "unpin", "lab", "nas.example.com:2222"]));
    assert!(pinned(&ssh_keys(&w).await).is_empty());
    ok(&w.d.cli(&[
        "ssh-key",
        "pin",
        "lab",
        "nas.example.com:2222",
        "--key",
        &second,
    ]));
    assert_eq!(pinned(&ssh_keys(&w).await)[0].key, second);
    // Not a host key line: refused.
    let bad = w.d.run(
        &[
            "ssh-key",
            "pin",
            "lab",
            "nas.example.com",
            "--key",
            "nonsense",
        ],
        "",
    );
    assert!(!bad.status.success());
}
