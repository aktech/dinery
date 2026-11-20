//! Database credentials: a Postgres (MySQL is not supported yet) that
//! agents query through dined's database proxy. The password stays sealed
//! on the control plane; a sandbox gets a placeholder that only its own
//! proxy accepts, and the proxy runs only on a machine on the database's
//! network (`MachineSettings::networks`).

use serde::{Deserialize, Serialize};

/// The engines dine's proxy speaks.
pub const ENGINES: &[&str] = &["postgres"];

/// What clients see of a database credential: never the password.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbInfo {
    pub engine: String,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    /// The machine network it is reached from (`MachineNetwork::name`).
    pub network: String,
    /// `disable`, `require` or `verify-full`.
    pub sslmode: String,
    /// The name its certificate is checked against, when not `host`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_name: Option<String>,
    /// It trusts a CA of its own rather than the public web roots.
    #[serde(default)]
    pub ca: bool,
    /// Agents may only read (the proxy's guard).
    pub read_only: bool,
    /// The longest a statement may run before the proxy cancels it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statement_timeout_ms: Option<u64>,
}

impl DbInfo {
    /// `user@host:port/database`.
    pub fn target(&self) -> String {
        format!(
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }
}

/// What logging in to a database found (`dine db test`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DbTest {
    pub user: String,
    /// The server's version, as it says it.
    pub server: String,
    pub superuser: bool,
    /// Tables outside the system schemas the role may insert into, change,
    /// delete from or empty.
    pub writable_tables: u64,
    /// The role may create objects in the database or one of its schemas.
    pub can_create: bool,
}

impl DbTest {
    pub fn can_write(&self) -> bool {
        self.superuser || self.writable_tables > 0 || self.can_create
    }

    /// One plain paragraph for the person who tested it.
    pub fn words(&self) -> String {
        let mut s = format!("Logged in as {} on {}. ", self.user, self.server);
        if !self.can_write() {
            s.push_str("This role can only read.");
            return s;
        }
        let mut what = Vec::new();
        if self.superuser {
            what.push("it is a superuser".to_owned());
        }
        if self.writable_tables > 0 {
            what.push(format!(
                "it can change {} table{}",
                self.writable_tables,
                if self.writable_tables == 1 { "" } else { "s" }
            ));
        }
        if self.can_create {
            what.push("it can create objects".to_owned());
        }
        s.push_str(&format!(
            "This role can write ({}). dine's read-only guard is a second layer, not a substitute: give agents a read-only role, for example: CREATE ROLE agents LOGIN PASSWORD '...'; GRANT pg_read_all_data TO agents;",
            what.join(", ")
        ));
        s
    }
}

/// An sslmode as dine takes it. `prefer` and `allow` fall back to plain
/// text without telling anyone, so they are refused.
pub fn sslmode(m: &str) -> Result<&'static str, String> {
    match m.trim().to_ascii_lowercase().as_str() {
        "disable" => Ok("disable"),
        "require" => Ok("require"),
        "verify-full" | "" => Ok("verify-full"),
        "verify-ca" => Err("sslmode verify-ca checks the CA but not the name: use verify-full, with --tls-name when the certificate's name is not the host".into()),
        other => Err(format!(
            "sslmode {other} is not one dine takes: use verify-full (the default), require, or disable for a database at a private address"
        )),
    }
}
