//! One context read out of a kubeconfig: the cluster's server and CA, and
//! the token or client certificate it logs in with. dine keeps these on
//! the control plane and gives a sandbox only a kubeconfig of its own,
//! pointing at dined's proxy (`kube_proxy`).
//!
//! Refused, with the reason: `insecure-skip-tls-verify`, a server that is
//! not https, user names and passwords, and auth plugins (`exec`,
//! `auth-provider`), whose credentials dine cannot hold for the sandbox.

use std::path::Path;
use yaml_rust2::{Yaml, YamlLoader};

/// The largest kubeconfig read.
pub const MAX_KUBECONFIG: usize = 1024 * 1024;

/// How a context logs in to its cluster.
#[derive(Clone, PartialEq, Eq)]
pub enum KubeAuth {
    Token(String),
    ClientCert {
        cert_pem: String,
        key_pem: String,
    },
    /// A managed cluster that logs in with its cloud's plugin: dined makes
    /// the token itself from one of the owner's cloud accounts.
    Cloud(CloudLogin),
}

/// How a managed cluster's plugin logs in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "cloud", rename_all = "snake_case")]
pub enum CloudLogin {
    /// `aws eks get-token`: a presigned STS GetCallerIdentity for the cluster.
    Eks { cluster: String, region: String },
    /// `gke-gcloud-auth-plugin`: a Google access token.
    Gke,
    /// `kubelogin get-token`: an Entra token for the cluster's server app.
    Aks { server_id: String },
}

/// The cloud login a known plugin stands for: `aws eks get-token`,
/// `aws-iam-authenticator token`, `gke-gcloud-auth-plugin`, `kubelogin`.
fn cloud_login(exec: &Yaml, server: &str) -> Option<CloudLogin> {
    let command = text(&exec["command"])?;
    let base = command.rsplit('/').next().unwrap_or(&command).to_owned();
    let args: Vec<String> = exec["args"]
        .as_vec()
        .map(|v| v.iter().filter_map(text).collect())
        .unwrap_or_default();
    let flag = |names: &[&str]| {
        args.iter()
            .position(|a| names.contains(&a.as_str()))
            .and_then(|i| args.get(i + 1).cloned())
            .or_else(|| {
                args.iter().find_map(|a| {
                    names
                        .iter()
                        .find_map(|n| a.strip_prefix(&format!("{n}=")).map(str::to_owned))
                })
            })
    };
    // eks.amazonaws.com servers name their region: ABC.gr7.<region>.eks...
    let server_region = || {
        server
            .strip_prefix("https://")?
            .split('.')
            .rev()
            .nth(3)
            .map(str::to_owned)
    };
    match base.as_str() {
        "aws" if args.iter().any(|a| a == "get-token") => Some(CloudLogin::Eks {
            cluster: flag(&["--cluster-name"])?,
            region: flag(&["--region"]).or_else(server_region)?,
        }),
        "aws-iam-authenticator" => Some(CloudLogin::Eks {
            cluster: flag(&["-i", "--cluster-id"])?,
            region: flag(&["--region"]).or_else(server_region)?,
        }),
        "gke-gcloud-auth-plugin" => Some(CloudLogin::Gke),
        "kubelogin" => Some(CloudLogin::Aks {
            server_id: flag(&["--server-id"])?,
        }),
        _ => None,
    }
}

impl std::fmt::Debug for KubeAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            KubeAuth::Token(_) => "Token(..)",
            KubeAuth::ClientCert { .. } => "ClientCert(..)",
            KubeAuth::Cloud(_) => "Cloud(..)",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KubeContext {
    pub name: String,
    pub server: String,
    /// The CA that signs the server's certificate, PEM. `None`: the server
    /// has a publicly trusted certificate.
    pub ca: Option<String>,
    pub auth: KubeAuth,
    /// The context's default namespace.
    pub namespace: Option<String>,
}

/// The entry named `name` in `list` (each `{name, <field>: {...}}`).
fn named<'a>(doc: &'a Yaml, list: &str, field: &str, name: &str) -> Option<&'a Yaml> {
    doc[list]
        .as_vec()?
        .iter()
        .find(|e| e["name"].as_str() == Some(name))
        .map(|e| &e[field])
}

fn text(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        _ => None,
    }
}

/// A `<x>-data` field (base64) or a `<x>` file beside the kubeconfig.
fn data_or_file(
    y: &Yaml,
    field: &str,
    base: Option<&Path>,
    what: &str,
) -> Result<Option<String>, String> {
    if let Some(d) = text(&y[format!("{field}-data").as_str()]) {
        let raw = data_encoding::BASE64
            .decode(d.trim().as_bytes())
            .map_err(|_| format!("{field}-data is not base64"))?;
        return String::from_utf8(raw)
            .map(Some)
            .map_err(|_| format!("{field}-data is not PEM text"));
    }
    let Some(file) = text(&y[field]) else {
        return Ok(None);
    };
    read_file(&file, base, what).map(Some)
}

fn read_file(file: &str, base: Option<&Path>, what: &str) -> Result<String, String> {
    let Some(base) = base else {
        return Err(format!(
            "{what} is a file ({file}); paste a kubeconfig with the data inline \
             (kubectl config view --minify --flatten), or use dine kube add on the machine that has the file"
        ));
    };
    let p = base.join(file);
    let meta = std::fs::metadata(&p).map_err(|e| format!("{what} {}: {e}", p.display()))?;
    if meta.len() > MAX_KUBECONFIG as u64 {
        return Err(format!("{what} {} is too large", p.display()));
    }
    std::fs::read_to_string(&p).map_err(|e| format!("{what} {}: {e}", p.display()))
}

/// Reads context `context` (else the current one) from kubeconfig `text`.
/// Files it names are read relative to `base`, and refused without one.
pub fn parse(
    text_in: &str,
    context: Option<&str>,
    base: Option<&Path>,
) -> Result<KubeContext, String> {
    if text_in.len() > MAX_KUBECONFIG {
        return Err("the kubeconfig is larger than 1 MiB".into());
    }
    let docs = YamlLoader::load_from_str(text_in).map_err(|e| format!("not a kubeconfig: {e}"))?;
    let doc = docs.first().ok_or("the kubeconfig is empty")?;
    if doc.as_hash().is_none() {
        return Err("not a kubeconfig: it is not a map of clusters, contexts and users".into());
    }
    let names: Vec<String> = doc["contexts"]
        .as_vec()
        .map(|v| v.iter().filter_map(|c| text(&c["name"])).collect())
        .unwrap_or_default();
    let name = match context {
        Some(c) => c.to_owned(),
        None => text(&doc["current-context"])
            .filter(|c| !c.is_empty())
            .ok_or_else(|| format!("name a context: {}", list(&names)))?,
    };
    let ctx = named(doc, "contexts", "context", &name).ok_or_else(|| {
        format!(
            "no context named {name} in this kubeconfig: {}",
            list(&names)
        )
    })?;
    let cluster_name =
        text(&ctx["cluster"]).ok_or_else(|| format!("context {name} names no cluster"))?;
    let cluster = named(doc, "clusters", "cluster", &cluster_name).ok_or_else(|| {
        format!("context {name} names cluster {cluster_name}, which is not in the kubeconfig")
    })?;
    let user_name = text(&ctx["user"]).ok_or_else(|| format!("context {name} names no user"))?;
    let user = named(doc, "users", "user", &user_name).ok_or_else(|| {
        format!("context {name} names user {user_name}, which is not in the kubeconfig")
    })?;

    let server =
        text(&cluster["server"]).ok_or_else(|| format!("cluster {cluster_name} has no server"))?;
    if !server.starts_with("https://") {
        return Err(format!(
            "cluster {cluster_name}'s server {server} is not https: dine sends cluster credentials only over TLS"
        ));
    }
    if cluster["insecure-skip-tls-verify"].as_bool() == Some(true) {
        return Err(format!(
            "cluster {cluster_name} sets insecure-skip-tls-verify: dine checks the server's certificate, so give its CA instead"
        ));
    }
    let ca = data_or_file(cluster, "certificate-authority", base, "the cluster's CA")?;

    let cloud = match user["exec"] {
        Yaml::BadValue | Yaml::Null => None,
        ref exec => cloud_login(exec, &server),
    };
    for (field, why) in [
        ("exec", "an exec plugin"),
        ("auth-provider", "an auth provider"),
        ("username", "a user name and password"),
        ("password", "a user name and password"),
    ] {
        if (field != "exec" || cloud.is_none())
            && !matches!(user[field], Yaml::BadValue | Yaml::Null)
        {
            let plugin = text(&user["exec"]["command"])
                .or_else(|| text(&user["auth-provider"]["name"]))
                .map(|c| format!(" ({c})"))
                .unwrap_or_default();
            return Err(format!(
                "user {user_name} logs in with {why}{plugin}: dine takes a token or a client certificate"
            ));
        }
    }
    let token = match text(&user["token"]) {
        Some(t) => Some(t),
        None => match text(&user["tokenFile"]) {
            Some(f) => Some(read_file(&f, base, "the token")?.trim().to_owned()),
            None => None,
        },
    };
    let cert = data_or_file(user, "client-certificate", base, "the client certificate")?;
    let key = data_or_file(user, "client-key", base, "the client key")?;
    let auth = match (token, cert, key) {
        _ if cloud.is_some() => KubeAuth::Cloud(cloud.expect("checked")),
        (Some(t), None, None) if !t.is_empty() => KubeAuth::Token(t),
        (None, Some(cert_pem), Some(key_pem)) => KubeAuth::ClientCert { cert_pem, key_pem },
        (None, Some(_), None) | (None, None, Some(_)) => {
            return Err(format!(
                "user {user_name} has a client certificate or key without the other"
            ));
        }
        (None, None, None) => {
            return Err(format!(
                "user {user_name} has no token or client certificate"
            ));
        }
        _ => {
            return Err(format!(
                "user {user_name} has both a token and a client certificate: keep one"
            ));
        }
    };
    Ok(KubeContext {
        name,
        server,
        ca,
        auth,
        namespace: text(&ctx["namespace"]).filter(|n| !n.is_empty()),
    })
}

fn list(names: &[String]) -> String {
    if names.is_empty() {
        "it has no contexts".into()
    } else {
        format!("it has {}", names.join(", "))
    }
}

impl KubeContext {
    /// A kubeconfig of only this context with everything inline, as JSON
    /// (which YAML readers take): what `dine kube add` sends dined.
    pub fn to_kubeconfig(&self) -> String {
        let b = |s: &str| data_encoding::BASE64.encode(s.as_bytes());
        let mut cluster = serde_json::json!({ "server": self.server });
        if let Some(ca) = &self.ca {
            cluster["certificate-authority-data"] = b(ca).into();
        }
        let user = match &self.auth {
            KubeAuth::Token(t) => serde_json::json!({ "token": t }),
            KubeAuth::ClientCert { cert_pem, key_pem } => serde_json::json!({
                "client-certificate-data": b(cert_pem),
                "client-key-data": b(key_pem),
            }),
            KubeAuth::Cloud(login) => {
                let (command, args): (&str, Vec<String>) = match login {
                    CloudLogin::Eks { cluster, region } => (
                        "aws",
                        vec![
                            "--region".into(),
                            region.clone(),
                            "eks".into(),
                            "get-token".into(),
                            "--cluster-name".into(),
                            cluster.clone(),
                        ],
                    ),
                    CloudLogin::Gke => ("gke-gcloud-auth-plugin", vec![]),
                    CloudLogin::Aks { server_id } => (
                        "kubelogin",
                        vec!["get-token".into(), "--server-id".into(), server_id.clone()],
                    ),
                };
                serde_json::json!({ "exec": {
                    "apiVersion": "client.authentication.k8s.io/v1beta1",
                    "command": command,
                    "args": args,
                }})
            }
        };
        let mut context = serde_json::json!({ "cluster": "c", "user": "u" });
        if let Some(ns) = &self.namespace {
            context["namespace"] = ns.clone().into();
        }
        serde_json::json!({
            "apiVersion": "v1",
            "kind": "Config",
            "current-context": self.name,
            "clusters": [{ "name": "c", "cluster": cluster }],
            "users": [{ "name": "u", "user": user }],
            "contexts": [{ "name": self.name, "context": context }],
        })
        .to_string()
    }
}
