//! Kubernetes clusters: fleet credentials holding one kubeconfig context.
//! The token or client key stays on the control plane; a sandbox granted
//! one gets a kubeconfig pointing at dined's proxy, which enforces the
//! limits here.

use serde::{Deserialize, Serialize};

/// The most namespaces one cluster's limit takes.
pub const MAX_NAMESPACES: usize = 64;

/// What clients see of a cluster credential: never the token or key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeInfo {
    /// The kubeconfig context it came from.
    pub context: String,
    pub server: String,
    /// "token" or "client certificate".
    pub auth: String,
    /// The context's default namespace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    /// The only namespaces agents may use; empty: every one.
    #[serde(default)]
    pub namespaces: Vec<String>,
    /// Agents may only get, list and watch.
    #[serde(default)]
    pub read_only: bool,
}

/// A namespace name as Kubernetes takes it: a DNS label (RFC 1123).
pub fn valid_namespace(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 63
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !n.starts_with('-')
        && !n.ends_with('-')
}

/// A namespace limit as kept: each valid, each once, at most [`MAX_NAMESPACES`].
pub fn namespaces(list: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for n in list {
        let n = n.trim();
        if !valid_namespace(n) {
            return Err(format!(
                "{n:?} is not a namespace name: lowercase letters, digits and -, at most 63"
            ));
        }
        if !out.iter().any(|o| o == n) {
            out.push(n.to_owned());
        }
    }
    if out.len() > MAX_NAMESPACES {
        return Err(format!(
            "a cluster takes at most {MAX_NAMESPACES} namespaces"
        ));
    }
    Ok(out)
}
