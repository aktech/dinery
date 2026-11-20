//! The control plane's database: secrets sealed at rest, a key kept apart
//! from the data directory, and a schema that migrates in place.

use dine::state::{Db, Key, KeySource};
use dine::vault::Credential;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn tmp() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let d = std::env::temp_dir().join(format!(
        "dine-state-db-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("data")).unwrap();
    d
}

fn source(home: &Path) -> KeySource {
    KeySource {
        credentials_dir: None,
        file: home.join("db.key"),
        data_dir: home.join("data"),
    }
}

fn cred(name: &str, value: &str) -> Credential {
    Credential {
        name: name.into(),
        env: "GH_TOKEN".into(),
        hosts: vec!["api.github.com".into()],
        value: value.into(),
        ..Default::default()
    }
}

/// Every byte SQLite keeps for the database: the file and its WAL.
fn on_disk(data: &Path) -> Vec<u8> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(data).unwrap().flatten() {
        all.extend(std::fs::read(e.path()).unwrap_or_default());
    }
    all
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[test]
fn credential_values_and_oauth_secrets_are_never_plaintext_in_the_database() {
    let home = tmp();
    let key = Key::load(&source(&home)).unwrap();
    let db = Db::open(&home.join("data/state.db"), key).unwrap();
    let mut c = cred("github-work", "value-marker-7f3a9");
    c.oauth = Some(dine::oauth::Refresh {
        token_url: "https://oauth2.example.com/token".into(),
        client_id: "client-id".into(),
        client_secret: "client-secret-marker-51c2".into(),
        refresh_token: "refresh-marker-90ad".into(),
        ..Default::default()
    });
    db.credential_put(&c).unwrap();
    db.secret_put("smtp-password", "smtp-marker-3b77").unwrap();
    let disk = on_disk(&home.join("data"));
    for marker in [
        "value-marker-7f3a9",
        "client-secret-marker-51c2",
        "refresh-marker-90ad",
        "smtp-marker-3b77",
    ] {
        assert!(!contains(&disk, marker), "{marker} is in the database file");
    }
    assert!(contains(&disk, "github-work"), "names stay readable");
    drop(db);

    let db = Db::open(
        &home.join("data/state.db"),
        Key::load(&source(&home)).unwrap(),
    )
    .unwrap();
    let back = db.credential_get("github-work").unwrap().unwrap();
    assert_eq!(back.value, "value-marker-7f3a9");
    assert_eq!(back.oauth.unwrap().refresh_token, "refresh-marker-90ad");
    assert_eq!(
        db.secret_get("smtp-password").unwrap().as_deref(),
        Some("smtp-marker-3b77")
    );
}

#[test]
fn a_database_opened_with_another_key_is_refused() {
    let home = tmp();
    let db = Db::open(
        &home.join("data/state.db"),
        Key::load(&source(&home)).unwrap(),
    )
    .unwrap();
    db.credential_put(&cred("a", "value-1")).unwrap();
    drop(db);
    std::fs::remove_file(home.join("db.key")).unwrap();
    let err = Db::open(
        &home.join("data/state.db"),
        Key::load(&source(&home)).unwrap(),
    )
    .err()
    .expect("a new key cannot open the old database");
    assert!(err.to_string().contains("key"), "{err}");
}

#[test]
fn the_key_file_is_made_private_outside_the_data_directory() {
    let home = tmp();
    Key::load(&source(&home)).unwrap();
    let mode = std::fs::metadata(home.join("db.key"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    // Readable by others: refused.
    std::fs::set_permissions(home.join("db.key"), std::fs::Permissions::from_mode(0o644)).unwrap();
    let err = Key::load(&source(&home)).expect_err("a readable key is refused");
    assert!(err.to_string().contains("0600"), "{err}");
    // Inside the data directory: refused.
    let inside = KeySource {
        file: home.join("data/db.key"),
        ..source(&home)
    };
    let err = Key::load(&inside).expect_err("a key next to the data is refused");
    assert!(err.to_string().contains("data directory"), "{err}");
}

#[test]
fn systemd_credentials_are_read_and_never_created() {
    let home = tmp();
    let creds = home.join("credentials");
    std::fs::create_dir_all(&creds).unwrap();
    let src = KeySource {
        credentials_dir: Some(creds.clone()),
        ..source(&home)
    };
    let err = Key::load(&src).expect_err("a missing systemd credential is an error");
    assert!(err.to_string().contains("LoadCredential"), "{err}");
    assert!(!home.join("db.key").exists(), "no fallback to the file");

    // The same key, given by systemd, opens a database made with the file.
    let made = Key::load(&source(&home)).unwrap();
    let db = Db::open(&home.join("data/state.db"), made).unwrap();
    db.credential_put(&cred("a", "value-1")).unwrap();
    drop(db);
    std::fs::copy(home.join("db.key"), creds.join("dine-db-key")).unwrap();
    std::fs::remove_file(home.join("db.key")).unwrap();
    let db = Db::open(&home.join("data/state.db"), Key::load(&src).unwrap()).unwrap();
    assert_eq!(db.credential_get("a").unwrap().unwrap().value, "value-1");
}

#[test]
fn reopening_keeps_the_schema_and_the_rows() {
    let home = tmp();
    let open = || {
        Db::open(
            &home.join("data/state.db"),
            Key::load(&source(&home)).unwrap(),
        )
        .unwrap()
    };
    let db = open();
    let v = db.schema_version().unwrap();
    assert!(v >= 1);
    db.credential_put(&cred("a", "value-1")).unwrap();
    db.credential_put(&cred("b", "value-2")).unwrap();
    assert!(db.credential_remove("b").unwrap());
    drop(db);
    let db = open();
    assert_eq!(db.schema_version().unwrap(), v);
    let names: Vec<String> = db
        .credentials()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["a"]);
    let mode = std::fs::metadata(home.join("data/state.db"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "only the owner reads the database");
}
