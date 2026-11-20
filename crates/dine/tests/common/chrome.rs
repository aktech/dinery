//! A Chrome profile directory as Chrome leaves it, and its archive, for
//! the tests of Chrome profiles.

use data_encoding::BASE64;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Text only the profile's local storage holds, to look for on disk.
pub const MARK: &str = "local-storage-mark-5d0e";

/// A Chrome profile directory as Chrome leaves it: a Cookies database with
/// one cookie per host (Chrome's own schema, the columns dine reads), and
/// local storage. A cookie's value is sealed as a sandbox's Chrome seals it,
/// unless `locked`: then as another computer's keyring would.
pub fn chrome_dir(hosts: &[(&str, bool)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dine-chrome-dir-{}-{}",
        std::process::id(),
        super::unique()
    ));
    let default = dir.join("Default");
    std::fs::create_dir_all(default.join("Local Storage/leveldb")).unwrap();
    std::fs::write(
        default.join("Local Storage/leveldb/000003.log"),
        format!("_https://github.com\0\u{1}theme{MARK}"),
    )
    .unwrap();
    std::fs::write(default.join("Local Storage/leveldb/LOCK"), "").unwrap();
    // Not session state: left out of the profile.
    std::fs::write(default.join("History"), MARK).unwrap();
    let c = rusqlite::Connection::open(default.join("Cookies")).unwrap();
    c.execute_batch(
        "CREATE TABLE cookies (creation_utc INTEGER NOT NULL, host_key TEXT NOT NULL,
         top_frame_site_key TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL,
         encrypted_value BLOB NOT NULL, path TEXT NOT NULL, expires_utc INTEGER NOT NULL);
         CREATE TABLE meta (key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR);
         INSERT INTO meta VALUES ('version', '24');",
    )
    .unwrap();
    for (i, (h, locked)) in hosts.iter().enumerate() {
        let enc = match locked {
            false => dine::chrome_profile::seal_basic(b"session-1", h),
            true => b"v11-sealed-by-another-keyring-0123456".to_vec(),
        };
        c.execute(
            "INSERT INTO cookies VALUES (?1, ?2, '', 'sid', '', ?3, '/', 0)",
            rusqlite::params![i as i64, h, enc],
        )
        .unwrap();
    }
    dir
}

/// `dir` as the tar the app uploads, in base64.
pub fn archive_of(dir: &Path, paths: &[&str]) -> String {
    let out = Command::new("tar")
        .arg("-cf")
        .arg("-")
        .arg("-C")
        .arg(dir)
        .args(paths)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    BASE64.encode(&out.stdout)
}
