//! What a host needs to be the fleet's control plane, made by dine itself:
//! `dine machine set --control-plane` runs `prepare_control_plane`, and
//! `dine machine check` runs `check_control_plane`.
//!
//! - The database key: 32 random bytes in base64, mode 0600, in its own
//!   file outside the data directory (`~/.config/dine/db.key`).
//! - A drop-in for dined's systemd user unit,
//!   `~/.config/systemd/user/dined.service.d/control-plane.conf`, with
//!   `LoadCredential=dine-db-key:<key file>`: systemd then hands dined the
//!   key in `$CREDENTIALS_DIRECTORY`, and dined reads it there.
//!
//! Nothing else: the control plane talks to workers over the fleet's iroh
//! connections, so it needs no port, certificate or DNS name of its own.

use crate::state::{CREDENTIAL, Key, KeySource};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// Where things go on this host.
#[derive(Debug, Clone)]
pub struct Host {
    pub data_dir: PathBuf,
    pub key_file: PathBuf,
    /// The systemd user unit directory that holds `dined.service`.
    pub unit_dir: PathBuf,
    pub systemctl: String,
}

impl Host {
    pub fn from_env(data_dir: PathBuf) -> Host {
        let key_file = KeySource::from_env(&data_dir).file;
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let unit_dir = var("DINE_UNIT_DIR").unwrap_or_else(|| {
            var("XDG_CONFIG_HOME")
                .or_else(|| var("HOME").map(|h| h.join(".config")))
                .unwrap_or_else(|| "/".into())
                .join("systemd/user")
        });
        Host {
            data_dir,
            key_file,
            unit_dir,
            systemctl: crate::units::program("DINE_SYSTEMCTL", "systemctl")
                .display()
                .to_string(),
        }
    }

    fn drop_in(&self) -> PathBuf {
        self.unit_dir.join("dined.service.d/control-plane.conf")
    }

    fn drop_in_text(&self) -> String {
        format!(
            "# Written by `dine machine set --control-plane`: systemd hands dined\n\
             # the key of the fleet's state database in $CREDENTIALS_DIRECTORY.\n\
             [Service]\nLoadCredential={CREDENTIAL}:{}\n",
            self.key_file.display()
        )
    }

    fn has_unit(&self) -> bool {
        self.unit_dir.join("dined.service").exists()
    }
}

/// One line of `dine machine check`.
#[derive(Debug, Clone)]
pub struct Check {
    pub ok: bool,
    pub what: String,
    /// The dine command that fixes it.
    pub fix: String,
}

const FIX: &str = "run: dine machine set --control-plane";

/// Makes what this host lacks to be the control plane, and says what it did.
pub fn prepare_control_plane(h: &Host) -> anyhow::Result<Vec<String>> {
    let mut done = Vec::new();
    if let Ok(m) = std::fs::metadata(&h.key_file)
        && m.permissions().mode() & 0o077 != 0
    {
        std::fs::set_permissions(&h.key_file, std::fs::Permissions::from_mode(0o600))?;
        done.push(format!(
            "made {} readable by you only",
            h.key_file.display()
        ));
    }
    let existed = h.key_file.exists();
    Key::load(&KeySource {
        credentials_dir: None,
        file: h.key_file.clone(),
        data_dir: h.data_dir.clone(),
    })?;
    if !existed {
        done.push(format!(
            "made the database key {} (back it up: without it the fleet's secrets cannot be read)",
            h.key_file.display()
        ));
    }
    if h.has_unit() {
        let want = h.drop_in_text();
        if std::fs::read_to_string(h.drop_in()).ok().as_deref() != Some(want.as_str()) {
            std::fs::create_dir_all(h.drop_in().parent().expect("has a parent"))?;
            crate::fsutil::write_private(&h.drop_in(), want.as_bytes())?;
            done.push(format!("wrote {}", h.drop_in().display()));
        }
        let out = std::process::Command::new(&h.systemctl)
            .args(["--user", "daemon-reload"])
            .output()
            .map_err(|e| anyhow::anyhow!("running {}: {e}", h.systemctl))?;
        anyhow::ensure!(
            out.status.success(),
            "systemctl --user daemon-reload failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    } else {
        done.push(format!(
            "no dined.service in {}: dined reads the key from the file",
            h.unit_dir.display()
        ));
    }
    Ok(done)
}

/// What this host has, and lacks, to be the control plane.
pub fn check_control_plane(h: &Host) -> Vec<Check> {
    let mut out = Vec::new();
    let key = match std::fs::metadata(&h.key_file) {
        Err(_) => Check {
            ok: false,
            what: format!("database key {}: missing", h.key_file.display()),
            fix: FIX.into(),
        },
        Ok(m) if m.permissions().mode() & 0o077 != 0 => Check {
            ok: false,
            what: format!(
                "database key {}: others may read it",
                h.key_file.display()
            ),
            fix: FIX.into(),
        },
        Ok(_) => match Key::load(&KeySource {
            credentials_dir: None,
            file: h.key_file.clone(),
            data_dir: h.data_dir.clone(),
        }) {
            Ok(_) => Check {
                ok: true,
                what: format!("database key {}: 0600, outside the data directory", h.key_file.display()),
                fix: String::new(),
            },
            Err(e) => Check {
                ok: false,
                what: format!("database key: {e:#}"),
                fix: "set DINE_DB_KEY_FILE to a file outside the data directory, then run: dine machine set --control-plane".into(),
            },
        },
    };
    out.push(key);
    if h.has_unit() {
        let ok =
            std::fs::read_to_string(h.drop_in()).ok().as_deref() == Some(h.drop_in_text().as_str());
        out.push(Check {
            ok,
            what: match ok {
                true => format!(
                    "{}: hands dined the key (LoadCredential)",
                    h.drop_in().display()
                ),
                false => format!("{}: missing or out of date", h.drop_in().display()),
            },
            fix: FIX.into(),
        });
    }
    out
}
