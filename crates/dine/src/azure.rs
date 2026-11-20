//! Azure for a sandbox, with nothing credential-like inside it. dined
//! mints each resource's access token from a service principal on the
//! host (client credentials) and gives it to msb as the value of that
//! resource's secret, which msb puts in the Authorization header only on
//! the resource's hosts. The sandbox gets a managed-identity endpoint
//! instead (the App Service protocol, which MSAL, azure-identity and the
//! Azure CLI read from `IDENTITY_ENDPOINT` and `IDENTITY_HEADER`): it
//! answers a placeholder for each resource, never a token.
//!
//! The identity header is not a credential to Azure. Like App Service's,
//! it only shows a request came from a process that read the sandbox's
//! environment, not from a page or service tricked into fetching a URL.

use crate::oauth::{self, Fresh, RefreshError};
use dine_proto::audit::Entry;
use http_body_util::Full;
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncRead, AsyncWrite};

/// Entra ID for the public cloud.
pub const AUTHORITY: &str = "https://login.microsoftonline.com";

/// [`AUTHORITY`], or a stand-in's (`DINE_AZURE_AUTHORITY`, tests).
pub fn authority() -> String {
    std::env::var("DINE_AZURE_AUTHORITY").unwrap_or_else(|_| AUTHORITY.into())
}

/// The endpoint's path inside the sandbox.
pub const PATH: &str = "/msi/token";

/// The only App Service protocol version clients send.
pub const API_VERSION: &str = "2019-08-01";

/// How long a placeholder is said to last. It never changes, only the
/// token msb puts in its place does, so this only sets how often a client
/// asks again.
pub const LIFETIME_SECS: u64 = 3600;

/// One Azure resource (audience) a token can be for, and the hosts that
/// take a token for it.
#[derive(Debug, PartialEq, Eq)]
pub struct Resource {
    /// What a grant names it by.
    pub key: &'static str,
    /// How clients ask for it, lower case, without `/.default` or a
    /// trailing slash.
    pub ids: &'static [&'static str],
    /// The scope dined mints the real token for.
    pub scope: &'static str,
    /// Where msb puts the real token. `*.x` is x and its subdomains.
    pub hosts: &'static [&'static str],
}

/// The resources dined serves. Anything else (the AKS server app that
/// kubelogin asks for, container registries) is refused.
pub const RESOURCES: &[Resource] = &[
    Resource {
        key: "arm",
        // The Azure CLI asks for management.core.windows.net; the SDKs
        // for management.azure.com. Resource Manager takes either.
        ids: &[
            "https://management.azure.com",
            "https://management.core.windows.net",
        ],
        scope: "https://management.azure.com/.default",
        hosts: &["management.azure.com"],
    },
    Resource {
        key: "graph",
        ids: &["https://graph.microsoft.com"],
        scope: "https://graph.microsoft.com/.default",
        hosts: &["graph.microsoft.com"],
    },
    Resource {
        key: "keyvault",
        ids: &["https://vault.azure.net"],
        scope: "https://vault.azure.net/.default",
        hosts: &["*.vault.azure.net"],
    },
    Resource {
        key: "storage",
        ids: &["https://storage.azure.com"],
        scope: "https://storage.azure.com/.default",
        hosts: &[
            "*.blob.core.windows.net",
            "*.queue.core.windows.net",
            "*.table.core.windows.net",
            "*.file.core.windows.net",
            "*.dfs.core.windows.net",
        ],
    },
    Resource {
        key: "loganalytics",
        ids: &["https://api.loganalytics.io"],
        scope: "https://api.loganalytics.io/.default",
        hosts: &["api.loganalytics.io"],
    },
];

/// The resource a client asked for, however it spelled it: a resource
/// (`https://management.azure.com/`) or a scope (`.../.default`).
pub fn resource(asked: &str) -> Option<&'static Resource> {
    let a = asked.trim().to_ascii_lowercase();
    let a = a.strip_suffix("/.default").unwrap_or(&a);
    let a = a.trim_end_matches('/');
    RESOURCES.iter().find(|r| r.ids.contains(&a))
}

/// How dined proves it is the app: the client secret the owner stored,
/// or dine's own certificate (`azure_cert`), whose key never leaves dined.
#[derive(Clone)]
pub enum ClientAuth {
    Secret(String),
    Certificate(Arc<crate::azure_cert::AppKey>),
}

/// A service principal. Held by dined only.
#[derive(Clone)]
pub struct ServicePrincipal {
    /// [`AUTHORITY`], or another cloud's (or a test's).
    pub authority: String,
    pub tenant: String,
    pub client_id: String,
    pub auth: ClientAuth,
}

impl std::fmt::Debug for ServicePrincipal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServicePrincipal")
            .field("authority", &self.authority)
            .field("tenant", &self.tenant)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

impl ServicePrincipal {
    /// The tenant's v2 token endpoint. A tenant is a GUID or a domain, so
    /// anything else (a slash, a `?`) is refused rather than let it change
    /// where the secret is sent.
    pub fn token_url(&self) -> Result<String, String> {
        let t = &self.tenant;
        let ok = !t.is_empty()
            && t.len() <= 253
            && !t.starts_with('.')
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        if !ok || t.contains("..") {
            return Err(format!("{t:?} is not an Azure tenant id or domain"));
        }
        Ok(format!(
            "{}/{t}/oauth2/v2.0/token",
            self.authority.trim_end_matches('/')
        ))
    }
}

/// Mints an access token for `r` with the client credentials grant.
/// `now` is Unix seconds. Nothing secret is in an error.
pub async fn mint(
    http: &reqwest::Client,
    sp: &ServicePrincipal,
    r: &Resource,
    now: u64,
) -> Result<Fresh, RefreshError> {
    mint_scope(http, sp, r.scope, now).await
}

/// Mints an access token for `scope` (`<resource>/.default`).
pub async fn mint_scope(
    http: &reqwest::Client,
    sp: &ServicePrincipal,
    scope: &str,
    now: u64,
) -> Result<Fresh, RefreshError> {
    let url = sp.token_url().map_err(RefreshError::Refused)?;
    let body = {
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("grant_type", "client_credentials")
            .append_pair("scope", scope);
        client_auth(&mut form, sp, &url, now)?;
        form.finish()
    };
    oauth::token_request(http, &url, body, now).await
}

/// Whether `url` is https, or plain http to this machine (tests): read as
/// a URL, so `http://127.0.0.1:1@elsewhere/` is elsewhere.
pub fn https_or_local(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    match u.scheme() {
        "https" => u.host_str().is_some(),
        "http" => {
            u.host_str() == Some("127.0.0.1") && u.username().is_empty() && u.password().is_none()
        }
        _ => false,
    }
}

/// Adds the app's proof to a token request for `url`: its client id with
/// the secret, or with an assertion signed now. Either goes only to
/// https (or, for tests, this machine).
pub fn client_auth(
    form: &mut form_urlencoded::Serializer<'_, String>,
    sp: &ServicePrincipal,
    url: &str,
    now: u64,
) -> Result<(), RefreshError> {
    if !https_or_local(url) {
        return Err(RefreshError::Refused(format!(
            "{url} is not https: dine sends the app's credentials only over https"
        )));
    }
    form.append_pair("client_id", &sp.client_id);
    match &sp.auth {
        ClientAuth::Secret(s) => {
            form.append_pair("client_secret", s);
        }
        ClientAuth::Certificate(k) => {
            let a = k
                .assertion(&sp.client_id, url, now)
                .map_err(RefreshError::Failed)?;
            form.append_pair(
                "client_assertion_type",
                "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
            )
            .append_pair("client_assertion", &a);
        }
    }
    Ok(())
}

/// Whether a token expiring at `expires` should be minted again at `now`
/// (Unix seconds): within [`oauth::MARGIN_SECS`] of expiring, or none yet.
pub fn due(expires: u64, now: u64) -> bool {
    expires <= now + oauth::MARGIN_SECS
}

fn derive(key: &[u8], salt: &[u8], info: &str) -> [u8; 24] {
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(salt), key);
    let mut out = [0u8; 24];
    hk.expand(info.as_bytes(), &mut out).expect("24 bytes fit");
    out
}

/// The identity header sandbox `sandbox` is given: made from `key`, which
/// only dined has, so it is the same after dined restarts.
pub fn identity_header(key: &[u8], sandbox: &str) -> String {
    let out = derive(key, b"dine azure identity header", sandbox);
    data_encoding::BASE32_NOPAD.encode(&out).to_lowercase()
}

/// The variables that point MSAL, azure-identity and `az login --identity`
/// at the endpoint: the App Service protocol. dined must not set
/// `IDENTITY_SERVER_THUMBPRINT`, `IMDS_ENDPOINT` or `MSI_ENDPOINT` (they
/// pick another protocol), nor `AZURE_CLIENT_SECRET` (which makes
/// DefaultAzureCredential try a secret first).
pub fn guest_env(identity_header: &str) -> Vec<(String, String)> {
    vec![
        (
            "IDENTITY_ENDPOINT".into(),
            format!("http://127.0.0.1:{}{PATH}", dine_proto::mux::AZURE_PORT),
        ),
        ("IDENTITY_HEADER".into(), identity_header.into()),
    ]
}

/// The placeholder sandbox `sandbox` gets for resource `r` of credential
/// `credential`. It is shaped as a JWT because `az login --identity`
/// decodes the token, without checking it, for its tenant (`tid`). It is
/// unsigned (`alg` none) and its last part, made from `key`, differs for
/// every sandbox, credential and resource; it is the same after a restart,
/// so msb's secret keeps one placeholder while its value is rotated.
fn placeholder(
    key: &[u8],
    sandbox: &str,
    credential: &str,
    tenant: &str,
    client_id: &str,
    r: &Resource,
) -> String {
    let b64 =
        |v: serde_json::Value| data_encoding::BASE64URL_NOPAD.encode(v.to_string().as_bytes());
    let head = b64(serde_json::json!({ "alg": "none", "typ": "JWT" }));
    let claims = b64(serde_json::json!({
        "aud": r.ids[0],
        "iss": format!("https://sts.windows.net/{tenant}/"),
        "tid": tenant,
        "appid": client_id,
        "dine": "placeholder",
    }));
    let tail = derive(
        key,
        b"dine azure placeholder",
        &format!("{sandbox}\0{credential}\0{}", r.key),
    );
    format!(
        "{head}.{claims}.{}",
        data_encoding::BASE64URL_NOPAD.encode(&tail)
    )
}

/// A resource granted to the sandbox and its placeholder: msb's secret is
/// this placeholder on `resource.hosts`, in the Authorization header, with
/// the token [`mint`] makes for `resource` as its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub resource: &'static Resource,
    pub placeholder: String,
}

/// One Azure account granted to the sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// The credential's vault name.
    pub credential: String,
    pub tenant: String,
    /// The service principal's client id: a client asking with
    /// `client_id` (a user-assigned identity) gets this grant.
    pub client_id: String,
    pub tokens: Vec<Token>,
}

impl Grant {
    /// The grant of `resources` (keys from [`RESOURCES`]) for sandbox
    /// `sandbox`, with their placeholders made from `key`.
    pub fn new(
        key: &[u8],
        sandbox: &str,
        credential: &str,
        tenant: &str,
        client_id: &str,
        resources: &[&str],
    ) -> Result<Grant, String> {
        let tokens = resources
            .iter()
            .map(|k| {
                let r = RESOURCES
                    .iter()
                    .find(|r| r.key == *k)
                    .ok_or_else(|| format!("{k:?} is not an Azure resource dine serves"))?;
                Ok(Token {
                    resource: r,
                    placeholder: placeholder(key, sandbox, credential, tenant, client_id, r),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Grant {
            credential: credential.into(),
            tenant: tenant.into(),
            client_id: client_id.into(),
            tokens,
        })
    }
}

type Log = Box<dyn Fn(Entry) + Send + Sync>;

/// One sandbox's managed-identity endpoint: its identity header, the
/// accounts it holds now, and its audit log.
pub struct Endpoint {
    header: String,
    grants: Mutex<Vec<Grant>>,
    log: Log,
}

/// What the endpoint answers: a placeholder, or why not.
type Answer = Result<serde_json::Value, (StatusCode, String)>;

impl Endpoint {
    pub fn new(identity_header: String, log: Log) -> Endpoint {
        Endpoint {
            header: identity_header,
            grants: Mutex::default(),
            log,
        }
    }

    /// The accounts the sandbox holds from now on. The first answers a
    /// request that names no client id.
    pub fn set(&self, grants: Vec<Grant>) {
        *self.grants.lock().unwrap() = grants;
    }

    /// Serves one connection from the sandbox until it closes.
    pub async fn serve<IO>(self: &Arc<Self>, io: IO)
    where
        IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let me = self.clone();
        let svc = hyper::service::service_fn(move |req| {
            let me = me.clone();
            async move { Ok::<_, std::convert::Infallible>(me.answer(&req)) }
        });
        crate::http_conn::serve(io, svc, false).await;
    }

    fn answer(&self, req: &Request<Incoming>) -> Response<Full<Bytes>> {
        let query: Vec<(String, String)> =
            form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes())
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
        let asked = param(&query, "resource").unwrap_or("").to_owned();
        let mut credential = String::new();
        let result = self.check(req, &query, &mut credential);
        let (status, body) = match result {
            Ok(v) => (StatusCode::OK, v),
            Err((s, why)) => (
                s,
                serde_json::json!({ "statusCode": s.as_u16(), "message": why }),
            ),
        };
        (self.log)(Entry {
            at: now(),
            service: "azure".into(),
            credential,
            action: "token".into(),
            resource: asked,
            path: req
                .uri()
                .path_and_query()
                .map(|p| p.as_str().to_owned())
                .unwrap_or_default(),
            status: Some(status.as_u16()),
            refused: (status != StatusCode::OK)
                .then(|| body["message"].as_str().unwrap_or("").into()),
        });
        Response::builder()
            .status(status)
            .header("content-type", "application/json")
            .body(Full::new(Bytes::from(body.to_string())))
            .expect("a valid response")
    }

    fn check(
        &self,
        req: &Request<Incoming>,
        query: &[(String, String)],
        credential: &mut String,
    ) -> Answer {
        let param = |k| param(query, k);
        let refuse = |s: StatusCode, why: &str| Err((s, why.to_owned()));
        let given = req
            .headers()
            .get("x-identity-header")
            .map(|v| v.as_bytes())
            .unwrap_or_default();
        if !bool::from(given.ct_eq(self.header.as_bytes())) {
            return refuse(
                StatusCode::UNAUTHORIZED,
                "the X-IDENTITY-HEADER is missing or not this sandbox's",
            );
        }
        if req.method() != Method::GET || req.uri().path() != PATH {
            return refuse(StatusCode::NOT_FOUND, "only GET /msi/token is served here");
        }
        if param("api-version") != Some(API_VERSION) {
            return refuse(StatusCode::BAD_REQUEST, "api-version must be 2019-08-01");
        }
        if param("object_id").is_some() || param("mi_res_id").is_some() {
            return refuse(
                StatusCode::BAD_REQUEST,
                "pick an Azure account by client_id; object_id and mi_res_id are not supported",
            );
        }
        let grants = self.grants.lock().unwrap();
        let grant = match param("client_id") {
            Some(id) => grants.iter().find(|g| g.client_id.eq_ignore_ascii_case(id)),
            None => grants.first(),
        };
        let Some(grant) = grant else {
            return match grants.is_empty() {
                true => refuse(
                    StatusCode::NOT_FOUND,
                    "no Azure account is granted to this sandbox",
                ),
                false => refuse(
                    StatusCode::BAD_REQUEST,
                    "no Azure account with this client_id is granted to this sandbox",
                ),
            };
        };
        credential.clone_from(&grant.credential);
        let asked = param("resource").unwrap_or("");
        let Some(r) = resource(asked) else {
            return refuse(
                StatusCode::BAD_REQUEST,
                &format!("dine does not serve tokens for the resource {asked:?}"),
            );
        };
        let Some(t) = grant.tokens.iter().find(|t| t.resource.key == r.key) else {
            return refuse(
                StatusCode::FORBIDDEN,
                &format!("{asked} is not granted to this sandbox"),
            );
        };
        Ok(serde_json::json!({
            "access_token": t.placeholder,
            "expires_on": (now() + LIFETIME_SECS).to_string(),
            "resource": asked,
            "token_type": "Bearer",
            "client_id": grant.client_id,
        }))
    }
}

fn param<'a>(query: &'a [(String, String)], k: &str) -> Option<&'a str> {
    query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
