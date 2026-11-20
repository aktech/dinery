//! Google Cloud through dine. The service account key stays on the host:
//! dined signs a JWT with it and trades that for a short-lived access token
//! (Google's OAuth 2.0 for server to server applications), which msb swaps
//! into requests to Google's APIs. The sandbox only ever sees a
//! placeholder, which its Google libraries read from a fake metadata
//! server, as on a Compute Engine VM.
//!
//! Clients find that server through three variables, all set to its
//! address: `GCE_METADATA_HOST` (Python, Go, Node), `GCE_METADATA_IP`
//! (Python's ping, Node) and `GCE_METADATA_ROOT` (gcloud). gcloud counts
//! itself on GCE only when `project/numeric-project-id` answers digits.
//! Identity tokens are refused: one is a real, signed credential.

use crate::oauth::{Fresh, RefreshError};
use http_body_util::Full;
use hyper::body::Bytes;
use hyper::header;
use hyper::{Method, Request, Response, StatusCode};
use rustls::pki_types::PrivateKeyDer;
use rustls::pki_types::pem::PemObject;
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncWrite};

/// How long a minted access token is asked to last: Google's maximum.
const LIFETIME_SECS: u64 = 3600;

/// A service account key file, as the Google Cloud console downloads it.
#[derive(Clone)]
pub struct ServiceAccountKey {
    pub project_id: String,
    pub private_key_id: String,
    pub client_email: String,
    pub token_uri: String,
    key: Arc<ring::signature::RsaKeyPair>,
}

impl std::fmt::Debug for ServiceAccountKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceAccountKey")
            .field("project_id", &self.project_id)
            .field("private_key_id", &self.private_key_id)
            .field("client_email", &self.client_email)
            .field("token_uri", &self.token_uri)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct KeyFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    project_id: String,
    #[serde(default)]
    private_key_id: String,
    private_key: String,
    client_email: String,
    token_uri: String,
}

impl ServiceAccountKey {
    /// Reads a service account key file. Nothing secret is in an error.
    pub fn parse(json: &str) -> Result<ServiceAccountKey, String> {
        let f: KeyFile = serde_json::from_str(json).map_err(|_| {
            "this is not a service account key file (JSON with private_key, client_email and token_uri)"
                .to_owned()
        })?;
        if f.kind != "service_account" {
            return Err(format!(
                "this key file is of type {:?}, not service_account",
                f.kind
            ));
        }
        let der = match PrivateKeyDer::from_pem_slice(f.private_key.as_bytes()) {
            Ok(PrivateKeyDer::Pkcs8(d)) => d,
            _ => return Err("the private key is not a PKCS#8 PEM key".into()),
        };
        let key = ring::signature::RsaKeyPair::from_pkcs8(der.secret_pkcs8_der())
            .map_err(|_| "the private key is not a usable RSA key".to_owned())?;
        Ok(ServiceAccountKey {
            project_id: f.project_id,
            private_key_id: f.private_key_id,
            client_email: f.client_email,
            token_uri: f.token_uri,
            key: Arc::new(key),
        })
    }

    /// The signed JWT that asks the token endpoint for an access token with
    /// `scopes`, issued at `now` (Unix seconds) and valid for an hour.
    pub fn assertion(&self, scopes: &[String], now: u64) -> Result<String, String> {
        let b64 = |b: &[u8]| data_encoding::BASE64URL_NOPAD.encode(b);
        let header = serde_json::json!({
            "alg": "RS256",
            "typ": "JWT",
            "kid": self.private_key_id,
        });
        let claims = serde_json::json!({
            "iss": self.client_email,
            "scope": scopes.join(" "),
            "aud": self.token_uri,
            "iat": now,
            "exp": now + LIFETIME_SECS,
        });
        let signed = format!(
            "{}.{}",
            b64(header.to_string().as_bytes()),
            b64(claims.to_string().as_bytes())
        );
        let mut sig = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &ring::signature::RSA_PKCS1_SHA256,
                &ring::rand::SystemRandom::new(),
                signed.as_bytes(),
                &mut sig,
            )
            .map_err(|_| "could not sign the token request".to_owned())?;
        Ok(format!("{signed}.{}", b64(&sig)))
    }
}

/// Trades the key for an access token with `scopes` (the JWT bearer grant,
/// RFC 7523). `now` is Unix seconds. The signed assertion is itself good
/// for an hour, so it goes only to an https token endpoint (or plain http
/// on this machine, for tests). Nothing secret is in an error.
pub async fn mint(
    http: &reqwest::Client,
    key: &ServiceAccountKey,
    scopes: &[String],
    now: u64,
) -> Result<Fresh, RefreshError> {
    let safe = reqwest::Url::parse(&key.token_uri).is_ok_and(|u| {
        u.scheme() == "https"
            || (u.scheme() == "http"
                && matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")))
    });
    if !safe {
        return Err(RefreshError::Refused(format!(
            "the key's token endpoint {:?} is not an https URL",
            key.token_uri
        )));
    }
    let assertion = key.assertion(scopes, now).map_err(RefreshError::Failed)?;
    let body: String = form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer")
        .append_pair("assertion", &assertion)
        .finish();
    crate::oauth::token_request(http, &key.token_uri, body, now).await
}

/// How dine reaches a project with no key (`dine_proto::cloud::GcpFederation`).
pub use dine_proto::cloud::GcpFederation as Federation;

/// Where Google's APIs are. Tests point dined at stand-ins through its own
/// environment (`DINE_GCP_*`), which no sandbox reaches.
#[derive(Debug, Clone)]
pub struct Endpoints {
    /// The token exchange (STS) URL.
    pub sts: String,
    pub iam_credentials: String,
    pub iam: String,
    pub resource_manager: String,
    pub service_usage: String,
    /// Where an OAuth token is revoked.
    pub revoke: String,
    /// Where an OAuth code is exchanged.
    pub oauth_token: String,
}

impl Endpoints {
    pub fn google() -> Endpoints {
        Endpoints {
            sts: "https://sts.googleapis.com/v1/token".into(),
            iam_credentials: "https://iamcredentials.googleapis.com".into(),
            iam: "https://iam.googleapis.com".into(),
            resource_manager: "https://cloudresourcemanager.googleapis.com".into(),
            service_usage: "https://serviceusage.googleapis.com".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            oauth_token: "https://oauth2.googleapis.com/token".into(),
        }
    }

    /// Google's, unless dined's environment names stand-ins.
    pub fn from_env() -> Endpoints {
        let g = Endpoints::google();
        let v = |k: &str, d: String| std::env::var(k).unwrap_or(d);
        Endpoints {
            sts: v("DINE_GCP_STS", g.sts),
            iam_credentials: v("DINE_GCP_IAM_CREDENTIALS", g.iam_credentials),
            iam: v("DINE_GCP_IAM", g.iam),
            resource_manager: v("DINE_GCP_RESOURCE_MANAGER", g.resource_manager),
            service_usage: v("DINE_GCP_SERVICE_USAGE", g.service_usage),
            revoke: v("DINE_GCP_REVOKE", g.revoke),
            oauth_token: v("DINE_GCP_OAUTH_TOKEN", g.oauth_token),
        }
    }
}

/// Whether a token may be sent to `url`: https, or plain http on this
/// machine (tests).
pub(crate) fn safe_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            || (u.scheme() == "http"
                && matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")))
    })
}

/// How long dine's own token lives: only for the exchange right after.
const SUBJECT_TOKEN_SECS: u64 = 300;

/// The JWT dine trades at STS: from its issuer, as the account's subject,
/// to the pool's provider and nothing else.
pub fn subject_token(
    f: &Federation,
    key: &crate::oidc_issuer::SigningKey,
    now: u64,
) -> Result<String, String> {
    key.sign(&serde_json::json!({
        "iss": f.issuer,
        "sub": f.subject,
        "aud": f.audience(),
        "iat": now,
        "exp": now + SUBJECT_TOKEN_SECS,
    }))
}

/// A Google API error's words (`error.status` and `error.message`, or
/// OAuth's `error`), never the request's token.
pub(crate) fn google_error(status: u16, body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let e = &v["error"];
    let words = match (e.as_str(), e["status"].as_str(), e["message"].as_str()) {
        (Some(code), _, _) => match v["error_description"].as_str() {
            Some(d) => format!("{code} ({d})"),
            None => code.to_owned(),
        },
        (None, Some(s), Some(m)) => format!("{s}: {m}"),
        (None, None, Some(m)) => m.to_owned(),
        _ => format!("HTTP {status}"),
    };
    words.chars().take(400).collect()
}

/// Mints an access token for service account `email` with no key: dine's
/// own JWT is traded at STS for a federated token (RFC 8693), which then
/// asks IAM Credentials for the service account's token (an hour). The
/// federated token never leaves this function. Nothing secret is in an
/// error. Google refusing either step (4xx) is a refusal: the pool,
/// provider or binding was changed or removed.
pub async fn federated_mint(
    http: &reqwest::Client,
    e: &Endpoints,
    f: &Federation,
    key: &crate::oidc_issuer::SigningKey,
    email: &str,
    scopes: &[String],
    now: u64,
) -> Result<Fresh, RefreshError> {
    for u in [&e.sts, &e.iam_credentials] {
        if !safe_url(u) {
            return Err(RefreshError::Refused(format!("{u:?} is not an https URL")));
        }
    }
    if email.contains(['/', '?', '#', ':']) || !email.ends_with(".gserviceaccount.com") {
        return Err(RefreshError::Refused(format!(
            "{email:?} is not a service account"
        )));
    }
    let jwt = subject_token(f, key, now).map_err(RefreshError::Failed)?;
    let body: String = form_urlencoded::Serializer::new(String::new())
        .append_pair(
            "grant_type",
            "urn:ietf:params:oauth:grant-type:token-exchange",
        )
        .append_pair("audience", &f.audience())
        .append_pair("scope", CLOUD_PLATFORM)
        .append_pair(
            "requested_token_type",
            "urn:ietf:params:oauth:token-type:access_token",
        )
        .append_pair("subject_token", &jwt)
        .append_pair("subject_token_type", "urn:ietf:params:oauth:token-type:jwt")
        .finish();
    let sts = http
        .post(&e.sts)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body);
    let federated = match call(sts).await? {
        (200..=299, b) => serde_json::from_slice::<serde_json::Value>(&b)
            .ok()
            .and_then(|v| v["access_token"].as_str().map(str::to_owned))
            .filter(|t| !t.is_empty() && t.len() <= 16 * 1024)
            .ok_or_else(|| RefreshError::Failed("STS answered no token".into()))?,
        (c, b) => return Err(google_refusal("Google's STS", c, &b)),
    };
    let url = format!(
        "{}/v1/projects/-/serviceAccounts/{email}:generateAccessToken",
        e.iam_credentials.trim_end_matches('/')
    );
    let ask = http
        .post(url)
        .bearer_auth(&federated)
        .header("content-type", "application/json")
        .body(
            serde_json::json!({"scope": scopes, "lifetime": format!("{LIFETIME_SECS}s")})
                .to_string(),
        );
    let (c, b) = call(ask).await?;
    if !(200..=299).contains(&c) {
        return Err(google_refusal("IAM Credentials", c, &b));
    }
    let v: serde_json::Value = serde_json::from_slice(&b)
        .map_err(|_| RefreshError::Failed("IAM Credentials answered no JSON".into()))?;
    let access_token = v["accessToken"]
        .as_str()
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r', '\0']) && t.len() <= 8192)
        .ok_or_else(|| RefreshError::Failed("IAM Credentials answered no token".into()))?
        .to_owned();
    let expires = v["expireTime"]
        .as_str()
        .and_then(|t| t.parse::<jiff::Timestamp>().ok())
        .map(|t| t.as_second().max(0) as u64)
        .unwrap_or(now + LIFETIME_SECS)
        .min(now + LIFETIME_SECS * 12);
    Ok(Fresh {
        access_token,
        expires,
        scopes: scopes.to_vec(),
        refresh_token: None,
    })
}

const CLOUD_PLATFORM: &str = "https://www.googleapis.com/auth/cloud-platform";

/// Sends `r`, answering the status and at most 1 MiB of body.
async fn call(r: reqwest::RequestBuilder) -> Result<(u16, Vec<u8>), RefreshError> {
    let got = r
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| RefreshError::Failed("Google could not be reached".into()))?;
    let status = got.status().as_u16();
    let body = crate::avatar::capped(got, 1024 * 1024)
        .await
        .ok_or_else(|| RefreshError::Failed("Google's answer was cut off or too large".into()))?;
    Ok((status, body))
}

/// A refusal for a 4xx, else a failure to try again.
fn google_refusal(who: &str, code: u16, body: &[u8]) -> RefreshError {
    let why = format!("{who} answered {}", google_error(code, body));
    match code {
        400..=499 if code != 408 && code != 429 => RefreshError::Refused(why),
        _ => RefreshError::Failed(why),
    }
}

/// Whether a real access token expiring at `expires` should be minted
/// again at `now` (Unix seconds). The margin is wider than any Google
/// library's own (Node's is 5 minutes, Python's under 4, Go's 10 seconds),
/// so a client that refreshes early already gets the new lifetime.
pub fn due(expires: u64, now: u64) -> bool {
    expires <= now + crate::oauth::MARGIN_SECS
}

/// The Google identity a sandbox holds, as its metadata server shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The credential's vault name.
    pub credential: String,
    /// The service account's email.
    pub email: String,
    pub project_id: String,
    pub numeric_project_id: Option<String>,
    pub scopes: Vec<String>,
    /// What the sandbox gets for the access token: msb's placeholder.
    pub placeholder: String,
    /// When the real access token expires, Unix seconds.
    pub expires: u64,
}

type Log = Box<dyn Fn(dine_proto::audit::Entry) + Send + Sync>;

/// One sandbox's fake metadata server.
pub struct MetadataServer {
    /// The first is the VM's `default` account.
    identities: Mutex<Vec<Identity>>,
    log: Log,
}

impl MetadataServer {
    pub fn new(log: Log) -> MetadataServer {
        MetadataServer {
            identities: Mutex::default(),
            log,
        }
    }

    /// The identities the sandbox holds from now on, the first its
    /// `default`; none takes them away.
    pub fn set(&self, identities: Vec<Identity>) {
        *self.identities.lock().unwrap() = identities;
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

    fn answer<B>(&self, req: &Request<B>) -> Response<Full<Bytes>> {
        let ids = self.identities.lock().unwrap().clone();
        let path = req.uri().path();
        let query = req.uri().query().unwrap_or("");
        let full_path = match req.uri().query() {
            Some(q) => format!("{path}?{q}"),
            None => path.to_owned(),
        };
        let (action, id, mut reply) = route(&ids, path, query);
        if let Some(why) = refusal(req) {
            reply = Reply::Refused(StatusCode::FORBIDDEN, why);
        }
        let (code, refused, response) = reply.response();
        (self.log)(dine_proto::audit::Entry {
            at: now(),
            service: "gcp".into(),
            credential: id.map(|i| i.credential.clone()).unwrap_or_default(),
            action: action.into(),
            resource: path
                .strip_prefix("/computeMetadata/v1/")
                .unwrap_or(path)
                .to_owned(),
            path: full_path,
            status: Some(code),
            refused,
        });
        response
    }
}

/// Why a request is refused whatever its path, as GCE refuses it.
fn refusal<B>(req: &Request<B>) -> Option<String> {
    if req.headers().contains_key("x-forwarded-for") {
        return Some("a request through a proxy is not answered".into());
    }
    let flavor = req.headers().get("metadata-flavor");
    if flavor.is_none_or(|v| v.as_bytes() != b"Google") {
        return Some("Missing Metadata-Flavor:Google header.".into());
    }
    if req.method() != Method::GET {
        return Some(format!("{} is not answered here", req.method()));
    }
    None
}

enum Reply {
    Text(String),
    Json(serde_json::Value),
    NotFound,
    Refused(StatusCode, String),
}

impl Reply {
    /// The status, the reason it was refused if it was, and the answer.
    fn response(self) -> (u16, Option<String>, Response<Full<Bytes>>) {
        let (code, kind, body, refused) = match self {
            Reply::Text(t) => (StatusCode::OK, "application/text", t, None),
            Reply::NotFound => (
                StatusCode::NOT_FOUND,
                "text/plain",
                "not found".into(),
                None,
            ),
            Reply::Json(j) => (StatusCode::OK, "application/json", j.to_string(), None),
            Reply::Refused(c, why) => (c, "text/plain", why.clone(), Some(why)),
        };
        let r = Response::builder()
            .status(code)
            .header("metadata-flavor", "Google")
            .header(header::CONTENT_TYPE, kind)
            .header(header::SERVER, "dine metadata server")
            .body(Full::new(Bytes::from(body)))
            .expect("a valid response");
        (code.as_u16(), refused, r)
    }
}

/// What the metadata server answers at `path`, the audit log's action
/// for it and the identity it was about.
fn route<'a>(
    ids: &'a [Identity],
    path: &str,
    query: &str,
) -> (&'static str, Option<&'a Identity>, Reply) {
    // Without an identity the sandbox is not on "GCE" at all.
    let Some(first) = ids.first() else {
        return ("read", None, Reply::NotFound);
    };
    let account = path
        .strip_prefix("/computeMetadata/v1/instance/service-accounts/")
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(a, item)| {
            let id = match a {
                "default" => first,
                email => ids.iter().find(|i| i.email == email)?,
            };
            Some((id, item))
        });
    let (action, reply) = answer(ids, first, account, path, query);
    (action, Some(account.map_or(first, |(id, _)| id)), reply)
}

fn answer(
    ids: &[Identity],
    first: &Identity,
    account: Option<(&Identity, &str)>,
    path: &str,
    query: &str,
) -> (&'static str, Reply) {
    let not_found = || Reply::NotFound;
    let text = |t: &str| ("read", Reply::Text(t.to_owned()));
    let id = first;
    if path == "/" {
        return text("computeMetadata/\n");
    }
    let Some(key) = path.strip_prefix("/computeMetadata/v1/") else {
        return ("read", not_found());
    };
    let recursive = query.split('&').any(|kv| kv == "recursive=true");
    match key {
        "" => return text("instance/\nproject/\nuniverse/\n"),
        "instance" | "instance/" => return text("service-accounts/\n"),
        "instance/service-accounts" | "instance/service-accounts/" => {
            let emails: String = ids.iter().map(|i| format!("{}/\n", i.email)).collect();
            return text(&format!("default/\n{emails}"));
        }
        "project" | "project/" => return text("numeric-project-id\nproject-id\n"),
        "project/project-id" => return text(&id.project_id),
        "project/numeric-project-id" => {
            return match &id.numeric_project_id {
                Some(n) => text(n),
                None => ("read", not_found()),
            };
        }
        "universe/universe-domain" => return text("googleapis.com"),
        _ => {}
    }
    let Some((id, item)) = account else {
        return ("read", not_found());
    };
    let aliases = match std::ptr::eq(id, first) {
        true => vec!["default"],
        false => vec![],
    };
    match Some(item) {
        Some("") if recursive => (
            "read",
            Reply::Json(serde_json::json!({
                "aliases": aliases,
                "email": id.email,
                "scopes": id.scopes,
            })),
        ),
        Some("") => text("aliases\nemail\nidentity\nscopes\ntoken\n"),
        Some("aliases") => text(&aliases.iter().map(|a| format!("{a}\n")).collect::<String>()),
        Some("email") => text(&id.email),
        Some("scopes") => text(
            &id.scopes
                .iter()
                .map(|s| format!("{s}\n"))
                .collect::<String>(),
        ),
        Some("token") => (
            "token",
            Reply::Json(serde_json::json!({
                "access_token": id.placeholder,
                "expires_in": id.expires.saturating_sub(now()),
                "token_type": "Bearer",
            })),
        ),
        Some("identity") => (
            "identity",
            Reply::Refused(
                StatusCode::NOT_FOUND,
                "identity tokens are not handed out through dine: one is a real credential".into(),
            ),
        ),
        _ => ("read", not_found()),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
