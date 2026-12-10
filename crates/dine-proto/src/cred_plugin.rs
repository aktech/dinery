//! Credential plug-ins: programs the machine's owner installs that log in
//! to a service for a sandbox, for protocols where swapping a header does
//! not work (a Redis `AUTH`, a MySQL handshake, an LDAP bind). This module
//! is the contract shared by dined, the CLI and the SDKs: the manifest a
//! plug-in is installed with, and the messages on the private socket
//! between dined and a running plug-in. docs/credential-plugins.md is the
//! guide.
//!
//! The socket is a `SOCK_SEQPACKET` Unix socket on the plug-in's fd 3:
//! every message is one packet holding one JSON object, at most
//! [`MAX_MESSAGE`] bytes, and a message that hands over a socket carries
//! it as `SCM_RIGHTS` in the same packet.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The wire protocol version this side speaks.
pub const WIRE_VERSION: u32 = 1;
/// The manifest format this side reads.
pub const MANIFEST_VERSION: u32 = 1;
/// The manifest's file name in a plug-in's folder.
pub const MANIFEST_FILE: &str = "dine-plugin.json";
/// The fd a plug-in finds its socket to dined on.
pub const SOCKET_FD: i32 = 3;
/// The largest packet either side sends.
pub const MAX_MESSAGE: usize = 64 * 1024;
/// The capability dined offers: brokered upstream connections (`Dial`).
pub const CAP_DIAL: &str = "dial";
/// The most fields a manifest declares.
pub const MAX_FIELDS: usize = 16;
/// The most upstreams a manifest names.
pub const MAX_UPSTREAMS: usize = 32;
/// The longest value of a field that is not secret.
pub const MAX_FIELD: usize = 1024;
/// The longest value of a secret field (a PEM key fits).
pub const MAX_SECRET: usize = 16 * 1024;
/// The guest port Chrome's DevTools listen on, which a plug-in may not take.
const DEVTOOLS_PORT: u16 = 9222;

/// What the owner installs: `dine-plugin.json` in the plug-in's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// [`MANIFEST_VERSION`].
    pub manifest: u32,
    /// What credentials and the CLI call it: lowercase letters, digits and
    /// dashes, starting with a letter.
    pub name: String,
    /// The protocol it speaks, for people and the audit log ("redis").
    pub protocol: String,
    /// The program dined runs, relative to the plug-in's folder.
    pub exec: String,
    /// The port on 127.0.0.1 inside the sandbox its clients connect to.
    pub port: u16,
    /// What a credential of this plug-in holds.
    pub fields: Vec<Field>,
    /// Where it may connect, as `host:port`; a host may be `*.domain`.
    /// dined refuses every other connection it asks for.
    pub upstreams: Vec<String>,
    /// The variable the sandbox gets with `url`, ending in `_URL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    /// The value of `env`: `{placeholder}`, `{port}` and `{credential}`
    /// are filled in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One value a credential of the plug-in holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    /// A secret value is sealed on the control plane, read from standard
    /// input, and given to the plug-in only.
    #[serde(default)]
    pub secret: bool,
    /// A credential must set it. Default: yes.
    #[serde(default = "yes")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn yes() -> bool {
    true
}

impl Manifest {
    /// Reads and checks a manifest.
    pub fn parse(json: &[u8]) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_slice(json)
            .map_err(|e| format!("{MANIFEST_FILE} is not a valid manifest: {e}"))?;
        m.check()?;
        Ok(m)
    }

    /// Everything wrong with it, the first thing found.
    pub fn check(&self) -> Result<(), String> {
        if self.manifest != MANIFEST_VERSION {
            return Err(format!(
                "manifest version {} is not one this dine reads (it reads {MANIFEST_VERSION})",
                self.manifest
            ));
        }
        check_name(&self.name)?;
        if !is_label(&self.protocol) {
            return Err(format!(
                "protocol {:?}: lowercase letters, digits and dashes",
                self.protocol
            ));
        }
        check_exec(&self.exec)?;
        check_port(self.port)?;
        if self.fields.is_empty() || self.fields.len() > MAX_FIELDS {
            return Err(format!("a plug-in declares 1 to {MAX_FIELDS} fields"));
        }
        for (i, f) in self.fields.iter().enumerate() {
            if !is_field_name(&f.name) {
                return Err(format!(
                    "field {:?}: lowercase letters, digits and _, starting with a letter",
                    f.name
                ));
            }
            if self.fields[..i].iter().any(|g| g.name == f.name) {
                return Err(format!("field {} is declared twice", f.name));
            }
        }
        if !self.fields.iter().any(|f| f.secret) {
            return Err("a plug-in declares at least one secret field".into());
        }
        if self.upstreams.is_empty() || self.upstreams.len() > MAX_UPSTREAMS {
            return Err(format!("a plug-in names 1 to {MAX_UPSTREAMS} upstreams"));
        }
        for u in &self.upstreams {
            Upstream::parse(u)?;
        }
        match (&self.env, &self.url) {
            (None, None) => {}
            (Some(env), Some(url)) => {
                check_env(env)?;
                check_url(url)?;
            }
            _ => return Err("env and url go together".into()),
        }
        Ok(())
    }

    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// Whether `host:port` is one of its upstreams.
    pub fn allows(&self, host: &str, port: u16) -> bool {
        self.upstreams
            .iter()
            .filter_map(|u| Upstream::parse(u).ok())
            .any(|u| u.matches(host, port))
    }

    /// The upstream entry that allows `host:port`, if one does.
    pub fn upstream_for(&self, host: &str, port: u16) -> Option<Upstream> {
        self.upstreams
            .iter()
            .filter_map(|u| Upstream::parse(u).ok())
            .find(|u| u.matches(host, port))
    }

    /// The value of its variable in a sandbox, if it names one.
    pub fn sandbox_url(&self, credential: &str, placeholder: &str) -> Option<String> {
        let url = self.url.as_ref()?;
        Some(
            url.replace("{placeholder}", placeholder)
                .replace("{port}", &self.port.to_string())
                .replace("{credential}", credential),
        )
    }

    /// Checks a credential's values against the declared fields: every
    /// required field set, nothing undeclared, secret fields only among
    /// `secrets` and the others only among `fields`.
    pub fn check_values(
        &self,
        fields: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        for (k, v) in fields {
            match self.field(k) {
                None => return Err(format!("{} has no field {k}", self.name)),
                Some(f) if f.secret => {
                    return Err(format!(
                        "{k} is secret: send it on standard input, never as an argument"
                    ));
                }
                Some(_) if v.len() > MAX_FIELD || v.chars().any(char::is_control) => {
                    return Err(format!(
                        "{k}: at most {MAX_FIELD} bytes, with no control characters"
                    ));
                }
                Some(_) => {}
            }
        }
        for (k, v) in secrets {
            match self.field(k) {
                None => return Err(format!("{} has no field {k}", self.name)),
                Some(f) if !f.secret => return Err(format!("{k} is not a secret field")),
                Some(_) if v.is_empty() || v.len() > MAX_SECRET => {
                    return Err(format!("{k}: 1 to {MAX_SECRET} bytes"));
                }
                Some(_) => {}
            }
        }
        for f in self.fields.iter().filter(|f| f.required) {
            let set = match f.secret {
                true => secrets.contains_key(&f.name),
                false => fields.get(&f.name).is_some_and(|v| !v.is_empty()),
            };
            if !set {
                return Err(format!("{} needs field {}", self.name, f.name));
            }
        }
        Ok(())
    }
}

fn is_label(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.ends_with('-')
}

/// A plug-in's name: what credentials, the CLI and its folder use.
pub fn check_name(name: &str) -> Result<(), String> {
    match is_label(name) {
        true => Ok(()),
        false => Err(format!(
            "plug-in name {name:?}: 1 to 32 lowercase letters, digits and dashes, starting with a letter"
        )),
    }
}

fn is_field_name(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn check_exec(exec: &str) -> Result<(), String> {
    let ok = !exec.is_empty()
        && exec.len() <= 255
        && !exec.starts_with('/')
        && exec.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        });
    match ok {
        true => Ok(()),
        false => Err(format!(
            "exec {exec:?}: a path inside the plug-in's folder, of letters, digits, '.', '_' and '-'"
        )),
    }
}

/// A port a plug-in may serve on inside a sandbox: not a privileged one,
/// not one of dine's own.
pub fn check_port(port: u16) -> Result<(), String> {
    if port < 1024 || crate::mux::SERVICE_PORTS.contains(&port) || port == DEVTOOLS_PORT {
        return Err(format!(
            "port {port}: from 1024 up, and not one dine uses itself ({}-{}, {DEVTOOLS_PORT})",
            crate::mux::SERVICE_PORTS.start(),
            crate::mux::SERVICE_PORTS.end()
        ));
    }
    Ok(())
}

/// Variables a plug-in's may not be: those dine sets, and kinds agents and
/// their tools read to choose where their own traffic goes.
const ENV_PREFIXES: &[&str] = &[
    "DINE_",
    "MSB_",
    "ANTHROPIC_",
    "OPENAI_",
    "CLAUDE_",
    "CODEX_",
    "GEMINI_",
    "GOOGLE_",
    "AWS_",
    "AZURE_",
    "GH_",
    "GITHUB_",
    "HTTP_",
    "HTTPS_",
    "ALL_",
    "NO_",
    "NPM_",
    "PIP_",
    "UV_",
    "CARGO_",
];
const ENV_SUFFIXES: &[&str] = &[
    "_BASE_URL",
    "_INDEX_URL",
    "_API_URL",
    "_ENDPOINT_URL",
    "_PROXY_URL",
    "_REGISTRY_URL",
];
const ENV_TAKEN: &[&str] = &["DATABASE_URL"];

fn check_env(env: &str) -> Result<(), String> {
    if ENV_TAKEN.contains(&env)
        || ENV_PREFIXES.iter().any(|p| env.starts_with(p))
        || ENV_SUFFIXES.iter().any(|x| env.ends_with(x))
    {
        return Err(format!(
            "env {env:?} is one dine or agents' tools use for something else: name it after the plug-in's protocol (REDIS_URL)"
        ));
    }
    let ok = (5..=64).contains(&env.len())
        && env.starts_with(|c: char| c.is_ascii_uppercase())
        && env
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && env.ends_with("_URL");
    match ok {
        true => Ok(()),
        false => Err(format!(
            "env {env:?}: uppercase letters, digits and _, ending in _URL"
        )),
    }
}

fn check_url(url: &str) -> Result<(), String> {
    let mut rest = url;
    let mut placeholder = false;
    while let Some(i) = rest.find('{') {
        let end = rest[i..]
            .find('}')
            .ok_or_else(|| format!("url {url:?}: a '{{' is not closed"))?;
        match &rest[i + 1..i + end] {
            "placeholder" => placeholder = true,
            "port" | "credential" => {}
            other => return Err(format!("url {url:?}: {{{other}}} is not filled in")),
        }
        rest = &rest[i + end + 1..];
    }
    let chars_ok = url.len() <= 512
        && url
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":/@._~?&=%+-{}".contains(c));
    if !chars_ok {
        return Err(format!(
            "url {url:?}: at most 512 characters, of letters, digits and :/@._~?&=%+-"
        ));
    }
    if !placeholder {
        return Err(format!("url {url:?} must hold {{placeholder}}"));
    }
    // It points at the plug-in, in the sandbox, and nowhere else.
    let authority = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(""))
        .unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if host != "127.0.0.1:{port}" && host != "localhost:{port}" {
        return Err(format!(
            "url {url:?} must point at the plug-in in the sandbox: 127.0.0.1:{{port}}"
        ));
    }
    Ok(())
}

/// One entry of a manifest's `upstreams`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstream {
    /// A lowercase name, `*.domain`, or an IP address (without brackets).
    pub host: String,
    pub port: u16,
}

impl Upstream {
    pub fn parse(s: &str) -> Result<Upstream, String> {
        let bad = || {
            format!(
                "upstream {s:?}: host:port, the host a name, *.domain (two labels or more) or an IP address"
            )
        };
        let (host, port) = match s.strip_prefix('[') {
            Some(v6) => {
                let (h, p) = v6.split_once("]:").ok_or_else(bad)?;
                h.parse::<std::net::Ipv6Addr>().map_err(|_| bad())?;
                (h.to_owned(), p)
            }
            None => {
                let (h, p) = s.rsplit_once(':').ok_or_else(bad)?;
                (h.to_owned(), p)
            }
        };
        let port: u16 = port.parse().ok().filter(|p| *p > 0).ok_or_else(bad)?;
        let named = host.parse::<std::net::IpAddr>().is_ok() || {
            let name = host.strip_prefix("*.").unwrap_or(&host);
            let labels = name.split('.').count();
            valid_name(name) && (!host.starts_with("*.") || labels >= 2)
        };
        if !named {
            return Err(bad());
        }
        Ok(Upstream { host, port })
    }

    /// Whether a connection to `host:port` is this entry's. Names compare
    /// without case; `*.example.com` takes `a.example.com` and
    /// `a.b.example.com`, never `example.com`.
    pub fn matches(&self, host: &str, port: u16) -> bool {
        if port != self.port {
            return false;
        }
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        match self.host.strip_prefix("*.") {
            Some(domain) => host
                .strip_suffix(domain)
                .is_some_and(|l| l.ends_with('.') && l.len() > 1),
            None => match (
                host.parse::<std::net::IpAddr>(),
                self.host.parse::<std::net::IpAddr>(),
            ) {
                (Ok(a), Ok(b)) => a == b,
                _ => host == self.host,
            },
        }
    }

    /// Whether it names the machine itself (`localhost` or a loopback
    /// address): only then may a connection reach a loopback address.
    pub fn is_loopback(&self) -> bool {
        self.host == "localhost"
            || self
                .host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|a| a.is_loopback())
    }
}

fn valid_name(name: &str) -> bool {
    (1..=253).contains(&name.len())
        && name.split('.').all(|l| {
            (1..=63).contains(&l.len())
                && l.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        })
}

/// A plug-in credential's secret fields, as a request carries them: their
/// Debug form names them only.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secrets(pub BTreeMap<String, String>);

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.keys()).finish()
    }
}

/// What clients see of a plug-in credential: never a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredInfo {
    /// The plug-in that serves it.
    pub plugin: String,
    /// Its fields that are not secret.
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    /// The names of its secret fields, which are set.
    #[serde(default)]
    pub secrets: Vec<String>,
}

/// A plug-in installed on a machine, as clients see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
    /// The manifest, as installed (with the owner's changes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<Manifest>,
    /// SHA-256 of the installed folder.
    #[serde(default)]
    pub digest: String,
    /// Why it cannot run now (it changed since it was installed, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// dined to the plug-in.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToPlugin {
    /// The first message: the wire versions and capabilities dined offers.
    Hello {
        versions: Vec<u32>,
        capabilities: Vec<String>,
    },
    /// After the plug-in's `Hello`: the one credential it serves, for one
    /// sandbox. `secrets` are the real values; nothing else holds them.
    Start {
        /// The credential's name, as the sandbox knows it.
        credential: String,
        sandbox: String,
        /// What the sandbox's clients log in with: only this opens a
        /// session. It is not secret and opens nothing anywhere else.
        placeholder: String,
        fields: BTreeMap<String, String>,
        secrets: BTreeMap<String, String>,
    },
    /// A client in the sandbox connected; its socket is in this packet.
    Conn { conn: u64 },
    /// The answer to `Dial`: the connected socket is in this packet,
    /// unless `error` says why there is none.
    Dialed {
        dial: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Stop: dined kills the process shortly after.
    Shutdown { reason: String },
}

impl std::fmt::Debug for ToPlugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToPlugin::Start {
                credential,
                sandbox,
                fields,
                secrets,
                ..
            } => f
                .debug_struct("Start")
                .field("credential", credential)
                .field("sandbox", sandbox)
                .field("fields", fields)
                .field("secrets", &secrets.keys().collect::<Vec<_>>())
                .finish_non_exhaustive(),
            ToPlugin::Hello {
                versions,
                capabilities,
            } => f
                .debug_struct("Hello")
                .field("versions", versions)
                .field("capabilities", capabilities)
                .finish(),
            ToPlugin::Conn { conn } => f.debug_struct("Conn").field("conn", conn).finish(),
            ToPlugin::Dialed { dial, error } => f
                .debug_struct("Dialed")
                .field("dial", dial)
                .field("error", error)
                .finish(),
            ToPlugin::Shutdown { reason } => {
                f.debug_struct("Shutdown").field("reason", reason).finish()
            }
        }
    }
}

/// The plug-in to dined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromPlugin {
    /// The answer to dined's `Hello`: one of its versions, and the
    /// capabilities the plug-in uses (a subset of those offered).
    Hello {
        version: u32,
        #[serde(default)]
        capabilities: Vec<String>,
    },
    /// It took `Start` and serves connections from now on.
    Ready,
    /// Connect to `host:port` for connection `conn`; dined answers with
    /// `Dialed`, connecting only to the manifest's upstreams.
    Dial {
        dial: u64,
        conn: u64,
        host: String,
        port: u16,
    },
    /// How session `conn` ended, for the audit log (a line, no secret).
    End { conn: u64, reason: String },
    /// It cannot go on: dined logs `message` and stops it.
    Fatal { message: String },
}

/// The longest `End` reason or `Fatal` message dined keeps.
pub const MAX_REASON: usize = 200;

/// What `version` and `capabilities` a plug-in may answer `Hello` with.
pub fn check_hello(
    offered: &[u32],
    offered_caps: &[String],
    version: u32,
    caps: &[String],
) -> Result<(), String> {
    if !offered.contains(&version) {
        return Err(format!(
            "the plug-in speaks wire version {version}, and dined only {offered:?}"
        ));
    }
    if let Some(c) = caps.iter().find(|c| !offered_caps.contains(c)) {
        return Err(format!(
            "the plug-in asks for capability {c:?}, not offered"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redis() -> serde_json::Value {
        serde_json::json!({
            "manifest": 1,
            "name": "redis",
            "protocol": "redis",
            "exec": "bin/dine-redis-plugin",
            "port": 6379,
            "fields": [
                {"name": "host"},
                {"name": "port"},
                {"name": "user", "required": false},
                {"name": "password", "secret": true}
            ],
            "upstreams": ["cache.example.com:6379", "*.cache.example.net:6380", "10.0.0.5:6379"],
            "env": "REDIS_URL",
            "url": "redis://agent:{placeholder}@127.0.0.1:{port}/0"
        })
    }

    fn with(edit: impl FnOnce(&mut serde_json::Value)) -> Result<Manifest, String> {
        let mut v = redis();
        edit(&mut v);
        Manifest::parse(v.to_string().as_bytes())
    }

    #[test]
    fn a_full_manifest_reads() {
        let m = with(|_| {}).unwrap();
        assert_eq!(m.name, "redis");
        assert_eq!(m.port, 6379);
        assert!(m.field("password").unwrap().secret);
        assert!(m.field("host").unwrap().required);
        assert!(!m.field("user").unwrap().required);
    }

    #[test]
    fn an_unknown_key_or_version_is_refused() {
        assert!(with(|v| v["run_as_root"] = true.into()).is_err());
        let e = with(|v| v["manifest"] = 2.into()).unwrap_err();
        assert!(e.contains("version 2"), "{e}");
    }

    #[test]
    fn names_ports_and_exec_paths_are_checked() {
        for bad in ["", "Redis", "1redis", "re dis", "redis-", "a/b"] {
            assert!(with(|v| v["name"] = bad.into()).is_err(), "{bad:?}");
        }
        for bad in [0u16, 22, 1023, 7480, 7484, 7489, 9222] {
            assert!(with(|v| v["port"] = bad.into()).is_err(), "{bad}");
        }
        assert!(with(|v| v["port"] = 7490.into()).is_ok());
        for bad in [
            "/usr/bin/redis",
            "../x",
            "a/../b",
            "a//b",
            "",
            "a b",
            "./x",
            "x;y",
        ] {
            assert!(with(|v| v["exec"] = bad.into()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn fields_need_a_secret_and_unique_names() {
        let e = with(|v| v["fields"] = serde_json::json!([{"name": "host"}])).unwrap_err();
        assert!(e.contains("secret"), "{e}");
        let e = with(|v| {
            v["fields"] = serde_json::json!([{"name": "a", "secret": true}, {"name": "a"}])
        })
        .unwrap_err();
        assert!(e.contains("twice"), "{e}");
        assert!(
            with(|v| v["fields"] = serde_json::json!([{"name": "Pass", "secret": true}])).is_err()
        );
    }

    #[test]
    fn upstreams_must_be_hosts_with_ports() {
        for bad in [
            "*",
            "*:6379",
            "*.com:6379",
            "cache.example.com",
            "cache.example.com:0",
            "cache.example.com:http",
            "CACHE.example.com:1",
            "a b:1",
            "[::1:1",
        ] {
            assert!(
                with(|v| v["upstreams"] = serde_json::json!([bad])).is_err(),
                "{bad:?}"
            );
        }
        assert!(with(|v| v["upstreams"] = serde_json::json!(["[::1]:6379"])).is_ok());
        assert!(with(|v| v["upstreams"] = serde_json::json!([])).is_err());
    }

    #[test]
    fn upstreams_match_exactly_or_below_a_wildcard() {
        let m = with(|_| {}).unwrap();
        assert!(m.allows("cache.example.com", 6379));
        assert!(m.allows("Cache.Example.com.", 6379));
        assert!(!m.allows("cache.example.com", 6380));
        assert!(!m.allows("evil.cache.example.com", 6379));
        assert!(m.allows("a.cache.example.net", 6380));
        assert!(m.allows("a.b.cache.example.net", 6380));
        assert!(!m.allows("cache.example.net", 6380));
        assert!(!m.allows("xcache.example.net", 6380));
        assert!(m.allows("10.0.0.5", 6379));
        assert!(!m.allows("10.0.0.6", 6379));
        let v6 = Upstream::parse("[::1]:1").unwrap();
        assert!(v6.matches("0:0::1", 1));
        assert!(v6.is_loopback());
        assert!(Upstream::parse("localhost:1").unwrap().is_loopback());
        assert!(!Upstream::parse("10.0.0.5:1").unwrap().is_loopback());
    }

    #[test]
    fn env_and_url_are_checked_and_filled_in() {
        let m = with(|_| {}).unwrap();
        assert_eq!(
            m.sandbox_url("cache", "dine-plugin-ab"),
            Some("redis://agent:dine-plugin-ab@127.0.0.1:6379/0".into())
        );
        for bad in ["PATH", "LD_PRELOAD", "redis_url", "REDIS_URL'", "_URL"] {
            assert!(with(|v| v["env"] = bad.into()).is_err(), "{bad:?}");
        }
        for bad in [
            "redis://127.0.0.1:{port}",
            "redis://{placeholder}@x/'$(id)'",
            "redis://{placeholder}@{host}",
            "redis://{placeholder",
            "a b{placeholder}",
        ] {
            assert!(with(|v| v["url"] = bad.into()).is_err(), "{bad:?}");
        }
        assert!(
            with(|v| {
                v.as_object_mut().unwrap().remove("url");
            })
            .is_err()
        );
        let none = with(|v| {
            let o = v.as_object_mut().unwrap();
            o.remove("url");
            o.remove("env");
        })
        .unwrap();
        assert_eq!(none.sandbox_url("cache", "x"), None);
    }

    fn map(kv: &[(&str, &str)]) -> BTreeMap<String, String> {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_variable_cannot_take_over_one_dine_or_an_agent_reads_and_points_at_the_plugin() {
        for bad in [
            "DATABASE_URL",
            "ANTHROPIC_BASE_URL",
            "OPENAI_BASE_URL",
            "PIP_INDEX_URL",
            "UV_INDEX_URL",
            "NPM_CONFIG_REGISTRY_URL",
            "AWS_ENDPOINT_URL",
            "HTTPS_PROXY_URL",
            "DINE_X_URL",
            "GITHUB_API_URL",
        ] {
            assert!(with(|v| v["env"] = bad.into()).is_err(), "{bad}");
        }
        for ok in [
            "REDIS_URL",
            "MYSQL_URL",
            "LDAP_URL",
            "SMTP_URL",
            "MONGODB_URL",
        ] {
            assert!(with(|v| v["env"] = ok.into()).is_ok(), "{ok}");
        }
        for bad in [
            "redis://agent:{placeholder}@evil.example.com:{port}/0",
            "redis://agent:{placeholder}@127.0.0.1:1234/0",
            "redis://agent:{placeholder}@127.0.0.1.evil.example.com:{port}",
            "redis://{placeholder}@127.0.0.1:{port}@evil.example.com/",
            "{placeholder}",
        ] {
            assert!(with(|v| v["url"] = bad.into()).is_err(), "{bad}");
        }
        for ok in [
            "redis://agent:{placeholder}@127.0.0.1:{port}/0",
            "redis://agent:{placeholder}@localhost:{port}",
            "ldap://127.0.0.1:{port}/?pw={placeholder}",
        ] {
            assert!(with(|v| v["url"] = ok.into()).is_ok(), "{ok}");
        }
    }

    #[test]
    fn a_credentials_values_follow_the_fields() {
        let m = with(|_| {}).unwrap();
        let fields = map(&[("host", "cache.example.com"), ("port", "6379")]);
        let secrets = map(&[("password", "s3cret")]);
        m.check_values(&fields, &secrets).unwrap();
        // A secret never comes as a plain field, nor a plain one as secret.
        let e = m
            .check_values(
                &map(&[("host", "h"), ("port", "1"), ("password", "x")]),
                &secrets,
            )
            .unwrap_err();
        assert!(e.contains("standard input"), "{e}");
        assert!(
            m.check_values(&fields, &map(&[("password", "x"), ("host", "h")]))
                .is_err()
        );
        assert!(m.check_values(&map(&[("host", "h")]), &secrets).is_err());
        assert!(m.check_values(&fields, &map(&[])).is_err());
        assert!(
            m.check_values(&map(&[("host", "h"), ("port", "1"), ("db", "2")]), &secrets)
                .is_err()
        );
        assert!(
            m.check_values(&map(&[("host", "h\n"), ("port", "1")]), &secrets)
                .is_err()
        );
        assert!(m.check_values(&fields, &map(&[("password", "")])).is_err());
    }

    #[test]
    fn messages_are_tagged_json_and_debug_hides_secrets() {
        let start = ToPlugin::Start {
            credential: "cache".into(),
            sandbox: "dine-x".into(),
            placeholder: "dine-plugin-1".into(),
            fields: map(&[("host", "h")]),
            secrets: map(&[("password", "real-value-123")]),
        };
        let json = serde_json::to_string(&start).unwrap();
        assert!(json.starts_with("{\"type\":\"start\""), "{json}");
        assert_eq!(serde_json::from_str::<ToPlugin>(&json).unwrap(), start);
        let dbg = format!("{start:?}");
        assert!(!dbg.contains("real-value-123"), "{dbg}");
        let dial: FromPlugin =
            serde_json::from_str(r#"{"type":"dial","dial":1,"conn":2,"host":"h","port":6379}"#)
                .unwrap();
        assert_eq!(
            dial,
            FromPlugin::Dial {
                dial: 1,
                conn: 2,
                host: "h".into(),
                port: 6379
            }
        );
        let hello: FromPlugin = serde_json::from_str(r#"{"type":"hello","version":1}"#).unwrap();
        assert_eq!(
            hello,
            FromPlugin::Hello {
                version: 1,
                capabilities: vec![]
            }
        );
        assert!(serde_json::from_str::<FromPlugin>(r#"{"type":"exec","cmd":"sh"}"#).is_err());
    }

    #[test]
    fn a_requests_secrets_print_as_their_names_only() {
        let s = Secrets(map(&[("password", "real-value-123")]));
        let dbg = format!("{s:?}");
        assert!(
            !dbg.contains("real-value-123") && dbg.contains("password"),
            "{dbg}"
        );
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"password":"real-value-123"}"#
        );
    }

    #[test]
    fn hello_picks_an_offered_version_and_capabilities() {
        let caps = vec![CAP_DIAL.to_string()];
        check_hello(&[1], &caps, 1, &caps).unwrap();
        assert!(check_hello(&[1], &caps, 2, &[]).is_err());
        assert!(check_hello(&[1], &caps, 1, &["exec".into()]).is_err());
    }
}
