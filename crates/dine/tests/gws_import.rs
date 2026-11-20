//! `dine cred import-gws` reads the credentials the gws CLI saved, the way
//! gws 0.22 writes them: `credentials.enc` is a 12-byte nonce followed by
//! AES-256-GCM ciphertext of the authorized_user JSON, under the base64
//! key in `.encryption_key`; or plain `credentials.json`.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use dine::gws_import::read_gws;
use std::path::PathBuf;

const USER: &str = r#"{"type":"authorized_user","client_id":"client-1.apps.example","client_secret":"placeholder-client-secret","refresh_token":"placeholder-refresh-token"}"#;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dine-gws-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Writes `json` as gws's file backend does.
fn encrypted(tag: &str, json: &str) -> PathBuf {
    let d = dir(tag);
    let key = [7u8; 32];
    let nonce = [9u8; 12];
    let mut out = nonce.to_vec();
    out.extend(
        Aes256Gcm::new_from_slice(&key)
            .unwrap()
            .encrypt(Nonce::from_slice(&nonce), json.as_bytes())
            .unwrap(),
    );
    std::fs::write(d.join("credentials.enc"), out).unwrap();
    std::fs::write(
        d.join(".encryption_key"),
        data_encoding::BASE64.encode(&key) + "\n",
    )
    .unwrap();
    d
}

#[test]
fn reads_the_encrypted_credentials_with_the_key_file() {
    let u = read_gws(&encrypted("enc", USER)).unwrap();
    assert_eq!(u.client_id, "client-1.apps.example");
    assert_eq!(u.client_secret, "placeholder-client-secret");
    assert_eq!(u.refresh_token, "placeholder-refresh-token");
}

#[test]
fn reads_plain_credentials_json_when_there_is_no_encrypted_file() {
    let d = dir("plain");
    std::fs::write(d.join("credentials.json"), USER).unwrap();
    assert_eq!(read_gws(&d).unwrap().client_id, "client-1.apps.example");
}

#[test]
fn errors_name_the_files_and_never_the_values() {
    // The key that encrypted it is gone (the OS keyring held it).
    let d = encrypted("nokey", USER);
    std::fs::remove_file(d.join(".encryption_key")).unwrap();
    let e = read_gws(&d).unwrap_err().to_string();
    assert!(
        e.contains(".encryption_key") && e.contains("KEYRING_BACKEND=file"),
        "{e}"
    );

    // A different key.
    let d = encrypted("wrongkey", USER);
    std::fs::write(
        d.join(".encryption_key"),
        data_encoding::BASE64.encode(&[1u8; 32]),
    )
    .unwrap();
    let e = read_gws(&d).unwrap_err().to_string();
    assert!(e.contains("decrypt"), "{e}");

    let e = read_gws(&dir("empty")).unwrap_err().to_string();
    assert!(
        e.contains("credentials.enc") && e.contains("gws auth login"),
        "{e}"
    );

    for e in [
        read_gws(&encrypted(
            "sa",
            r#"{"type":"service_account","private_key":"placeholder-private-key"}"#,
        )),
        read_gws(&encrypted(
            "partial",
            r#"{"type":"authorized_user","client_id":"c","refresh_token":"placeholder-refresh-token"}"#,
        )),
    ] {
        let e = e.unwrap_err().to_string();
        assert!(!e.contains("placeholder-"), "a value leaked into: {e}");
    }
}
