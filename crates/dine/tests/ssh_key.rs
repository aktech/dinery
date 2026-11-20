//! SSH keys as dined keeps them: made here or read from an OpenSSH file,
//! checked against OpenSSH's own ssh-keygen.
use dine::ssh_key::{KeyError, PrivateKey};
use std::path::{Path, PathBuf};
use std::process::Command;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dine-sshkey-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn keygen(dir: &Path, kind: &str, passphrase: &str) -> (String, String) {
    let f = dir.join(format!("id_{kind}"));
    let ok = Command::new("ssh-keygen")
        .args([
            "-q",
            "-t",
            kind,
            "-N",
            passphrase,
            "-C",
            "alice@example.com",
            "-f",
        ])
        .arg(&f)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    (
        std::fs::read_to_string(&f).unwrap(),
        std::fs::read_to_string(f.with_extension("pub")).unwrap(),
    )
}

/// What ssh-keygen prints for a public key: `256 SHA256:... comment (ED25519)`.
fn fingerprint_of(dir: &Path, public: &str) -> String {
    let f = dir.join("check.pub");
    std::fs::write(&f, public).unwrap();
    let out = Command::new("ssh-keygen")
        .arg("-lf")
        .arg(&f)
        .output()
        .unwrap();
    assert!(out.status.success(), "ssh-keygen refused {public:?}");
    String::from_utf8(out.stdout)
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .to_owned()
}

#[test]
fn a_made_key_is_an_ed25519_key_openssh_reads() {
    let d = dir("gen");
    let k = PrivateKey::generate();
    let line = k.public_line("lab");
    assert!(line.starts_with("ssh-ed25519 AAAA"), "{line}");
    assert!(line.ends_with(" lab"));
    assert_eq!(fingerprint_of(&d, &line), k.fingerprint());
    // Two keys are never the same.
    assert_ne!(PrivateKey::generate().fingerprint(), k.fingerprint());
}

#[test]
fn a_key_survives_the_vault_value() {
    let k = PrivateKey::generate();
    let back = PrivateKey::from_value(&k.to_value()).unwrap();
    assert_eq!(back.fingerprint(), k.fingerprint());
    assert!(!k.to_value().contains('\n'));
    assert!(PrivateKey::from_value("ed25519:short").is_err());
}

#[test]
fn an_openssh_file_is_read_with_or_without_a_passphrase() {
    let d = dir("import");
    let (plain, plain_pub) = keygen(&d, "ed25519", "");
    let k = PrivateKey::from_openssh(&plain, None).unwrap();
    assert_eq!(k.fingerprint(), fingerprint_of(&d, &plain_pub));
    assert_eq!(k.comment(), "alice@example.com");

    let d = dir("import-locked");
    let (locked, locked_pub) = keygen(&d, "ed25519", "correct horse");
    assert!(matches!(
        PrivateKey::from_openssh(&locked, None),
        Err(KeyError::NeedsPassphrase)
    ));
    assert!(matches!(
        PrivateKey::from_openssh(&locked, Some("wrong")),
        Err(KeyError::WrongPassphrase)
    ));
    let k = PrivateKey::from_openssh(&locked, Some("correct horse")).unwrap();
    assert_eq!(k.fingerprint(), fingerprint_of(&d, &locked_pub));
}

#[test]
fn only_ed25519_keys_are_taken() {
    let d = dir("rsa");
    let (rsa, _) = keygen(&d, "rsa", "");
    match PrivateKey::from_openssh(&rsa, None) {
        Err(KeyError::Unsupported(t)) => assert_eq!(t, "ssh-rsa"),
        other => panic!("{:?}", other.map(|k| k.fingerprint())),
    }
    assert!(matches!(
        PrivateKey::from_openssh("not a key", None),
        Err(KeyError::Malformed(_))
    ));
}
