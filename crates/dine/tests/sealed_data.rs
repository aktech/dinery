//! A stolen copy of a machine's data directory leads to nothing: every
//! private key in it is sealed under the key kept outside it, and opens
//! again only with that key.

use crate::common;
use common::fake::{PROMPT, WIDGET, World};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The private keys a machine keeps in its data directory, those it has.
fn secret_files(data: &Path) -> Vec<PathBuf> {
    [
        "identity",
        "lan-gateway",
        "service-key",
        "chrome-proxy-key",
        "service-tls/key.der",
        "guard-tls/key.der",
        "connect-callback/key.der",
    ]
    .iter()
    .map(|f| data.join(f))
    .filter(|p| p.exists())
    .collect()
}

/// dined told to seal what is in the clear at once, not after an update's
/// health check could put an older build back.
fn seal_now() -> Vec<(String, String)> {
    vec![("DINE_SEAL_AFTER_MS".into(), "0".into())]
}

/// Until every private key file of `d` is sealed.
async fn wait_sealed(d: &common::Dine) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while secret_files(&d.home.join("data"))
        .iter()
        .any(|f| !dine::state::Sealed::is_sealed(&std::fs::read(f).unwrap_or_default()))
    {
        assert!(Instant::now() < deadline, "never sealed\n{}", d.log());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The stand-in dine-guest.
fn guest() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-msb.sh")
}

fn source(home: &Path) -> dine::state::KeySource {
    dine::state::KeySource {
        credentials_dir: None,
        file: home.join("db.key"),
        data_dir: home.join("data"),
    }
}

/// Every private key file is sealed: its bytes are not the key, the key
/// outside the data directory opens it, and the machine's identity in it
/// is the one dined runs as.
#[tokio::test]
async fn every_private_key_in_the_data_directory_is_sealed_and_opens_only_with_the_key() {
    let mut w = World::start_activated_with(seal_now());
    w.add_credential();
    let id =
        w.d.new_agent(&[WIDGET, PROMPT, "--agent", "claude", "--cred", "anthropic"]);
    w.wait_running(&id).await;
    let me = w.d.machine().await.id;
    wait_sealed(&w.d).await;
    w.d.crash();
    let data = w.d.home.join("data");
    let files = secret_files(&data);
    for f in ["identity", "lan-gateway", "service-key"] {
        assert!(
            files.contains(&data.join(f)),
            "no {f}: {files:?}\n{}",
            w.d.log()
        );
    }
    let sealed = dine::state::Sealed::new(&source(&w.d.home)).unwrap();
    for f in &files {
        let raw = std::fs::read(f).unwrap();
        assert!(
            dine::state::Sealed::is_sealed(&raw),
            "{} is in the clear",
            f.display()
        );
        let plain = sealed.read(f).unwrap().unwrap();
        assert!(
            !raw.windows(plain.len().min(16))
                .any(|w| plain.starts_with(w))
        );
    }
    let identity = sealed.identity().unwrap();
    assert_eq!(identity.public().to_string(), me);

    // With another key, nothing opens.
    let other = std::env::temp_dir().join(format!("dine-otherkey-{}", common::unique()));
    std::fs::create_dir_all(&other).unwrap();
    let wrong = dine::state::Sealed::new(&dine::state::KeySource {
        credentials_dir: None,
        file: other.join("db.key"),
        data_dir: data.clone(),
    })
    .unwrap();
    for f in &files {
        assert!(
            wrong.read(f).is_err(),
            "{} opened with another key",
            f.display()
        );
    }
    let _ = std::fs::remove_dir_all(other);
}

/// A copy of the data directory alone does not start as the machine: dined
/// refuses, saying why and what to do. With the key restored beside it,
/// it starts as the same machine.
#[tokio::test]
async fn a_copied_data_directory_starts_as_the_machine_only_with_its_key() {
    let mut w = World::start_activated_with(seal_now());
    let me = w.d.machine().await.id;
    wait_sealed(&w.d).await;
    w.d.crash();
    let stolen = std::env::temp_dir().join(format!("dine-stolen-{}", common::unique()));
    std::fs::create_dir_all(&stolen).unwrap();
    let copied = std::process::Command::new("cp")
        .arg("-a")
        .arg(w.d.home.join("data"))
        .arg(&stolen)
        .status()
        .unwrap();
    assert!(copied.success());
    let start = |home: &Path| {
        std::process::Command::new(env!("CARGO_BIN_EXE_dine"))
            .arg("daemon")
            .env("DINE_HOME", home)
            .env("DINE_BACKEND", "msb")
            .env("DINE_GUEST", guest())
            .env("DINE_MSB", "/bin/false")
            .env("DINE_RELAY", "https://relay.example.invalid.")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let out = start(&stolen).wait_with_output().unwrap();
    assert!(!out.status.success(), "dined started from a stolen copy");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("identity") && err.contains("key"), "{err}");

    // The restore: the data directory and the key file, together.
    let _ = std::fs::remove_file(stolen.join("db.key"));
    std::fs::copy(w.d.home.join("db.key"), stolen.join("db.key")).unwrap();
    let mut child = start(&stolen);
    let deadline = Instant::now() + Duration::from_secs(20);
    let id = loop {
        if let Ok(id) = dine::state::Sealed::new(&source(&stolen)).and_then(|s| s.identity())
            && stolen.join("dined.sock").exists()
        {
            break id;
        }
        assert!(Instant::now() < deadline, "the restored copy did not start");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(id.public().to_string(), me);
    let _ = std::fs::remove_dir_all(stolen);
}

/// An identity an older dine left in the clear is sealed in place once the
/// new build has run past an update's health check (here at once), and
/// stays the machine's identity.
#[tokio::test]
async fn an_identity_left_in_the_clear_is_sealed_in_place() {
    let key = iroh::SecretKey::generate();
    let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let env = vec![
        ("DINE_GUEST".to_owned(), guest().display().to_string()),
        ("DINE_BACKEND".to_owned(), "msb".to_owned()),
        ("DINE_MSB".to_owned(), "/bin/false".to_owned()),
        ("DINE_SEAL_AFTER_MS".to_owned(), "0".to_owned()),
    ];
    let mut d = common::Dine::start_with(env, |home| {
        let data = home.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("identity"), &hex).unwrap();
        let fleet = dine::fleet::Fleet::genesis(&key, "lab", "https://relay.example.net", 1);
        std::fs::write(data.join("fleet.json"), serde_json::to_vec(&fleet).unwrap()).unwrap();
    });
    assert_eq!(d.machine().await.id, key.public().to_string());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !dine::state::Sealed::is_sealed(&std::fs::read(d.home.join("data/identity")).unwrap()) {
        assert!(Instant::now() < deadline, "never sealed\n{}", d.log());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    d.crash();
    let raw = std::fs::read(d.home.join("data/identity")).unwrap();
    assert!(dine::state::Sealed::is_sealed(&raw));
    assert!(!String::from_utf8_lossy(&raw).contains(&hex));
    let back = dine::state::Sealed::new(&source(&d.home))
        .unwrap()
        .identity()
        .unwrap();
    assert_eq!(back.public(), key.public());
}

/// Right after an update, an identity in the clear stays as it was: if the
/// update fails its health check, the build put back reads only that.
#[tokio::test]
async fn a_new_build_leaves_the_clear_identity_readable_while_an_update_could_still_go_back() {
    let key = iroh::SecretKey::generate();
    let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
    let env = vec![
        ("DINE_GUEST".to_owned(), guest().display().to_string()),
        ("DINE_BACKEND".to_owned(), "msb".to_owned()),
        ("DINE_MSB".to_owned(), "/bin/false".to_owned()),
    ];
    let mut d = common::Dine::start_with(env, |home| {
        let data = home.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("identity"), &hex).unwrap();
        let fleet = dine::fleet::Fleet::genesis(&key, "lab", "https://relay.example.net", 1);
        std::fs::write(data.join("fleet.json"), serde_json::to_vec(&fleet).unwrap()).unwrap();
    });
    assert_eq!(d.machine().await.id, key.public().to_string());
    tokio::time::sleep(Duration::from_secs(2)).await;
    d.crash();
    assert_eq!(
        std::fs::read_to_string(d.home.join("data/identity")).unwrap(),
        hex
    );
}
