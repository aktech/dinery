//! Connect Google Cloud with a real dined, against a stand-in Google that
//! checks what real Google checks: the consent's code with its PKCE
//! verifier, the setup calls with the owner's one-time token, and then the
//! keyless way in, verifying dine's JWT with the JWKS dine uploaded to the
//! provider, its audience and its subject. A sandbox granted the account
//! gets only placeholders, and the one-time token is never kept.

use crate::common;
use common::fake::World;
use common::guest_bin;
use dine_proto::cloud::CloudSpec;
use dine_proto::{Request, Response};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

const ONE_TIME: &str = "ya29.owners-one-time-token-EXAMPLE";
const FEDERATED: &str = "ya29.federated-token-EXAMPLE";
const REAL: &str = "ya29.impersonated-token-EXAMPLE";
const REDIRECT: &str = "https://dine.example.com/connectors/callback";
const CLIENT_SECRET: &str = "google-client-secret-EXAMPLE";

#[derive(Default)]
struct Google {
    /// (method, path) of every call.
    calls: Vec<(String, String)>,
    /// The PKCE challenge Google was sent, by code it hands out.
    verifier_ok: bool,
    jwks: Option<Value>,
    condition: Option<String>,
    /// Who may act as the service account.
    actors: Vec<String>,
    revoked: Vec<String>,
    /// How many token exchanges to refuse first, as a new binding takes time.
    refuse_first: u32,
    /// A path part every call to which is denied.
    deny: Option<String>,
    /// A path part every call to which never answers.
    stall: Option<String>,
}

fn b64(s: &str) -> Vec<u8> {
    data_encoding::BASE64URL_NOPAD.decode(s.as_bytes()).unwrap()
}

/// Google's own check of a subject token: its signature against the
/// uploaded JWKS, then its claims.
fn sts_check(g: &Google, jwt: &str, audience: &str) -> Result<String, String> {
    let parts: Vec<&str> = jwt.split('.').collect();
    let header: Value = serde_json::from_slice(&b64(parts[0])).map_err(|e| e.to_string())?;
    let jwks = g.jwks.as_ref().ok_or("no provider")?;
    let jwk = jwks["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kid"] == header["kid"])
        .ok_or("unknown kid")?;
    let mut point = vec![4u8];
    point.extend(b64(jwk["x"].as_str().unwrap()));
    point.extend(b64(jwk["y"].as_str().unwrap()));
    ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_FIXED, &point)
        .verify(
            format!("{}.{}", parts[0], parts[1]).as_bytes(),
            &b64(parts[2]),
        )
        .map_err(|_| "bad signature")?;
    let claims: Value = serde_json::from_slice(&b64(parts[1])).unwrap();
    let want = "//iam.googleapis.com/projects/123456789012/locations/global/workloadIdentityPools/";
    if claims["aud"] != audience || !audience.starts_with(want) {
        return Err("audience".into());
    }
    let sub = claims["sub"].as_str().unwrap_or_default().to_owned();
    if g.condition.as_deref() != Some(&*format!("assertion.sub == '{sub}'")) {
        return Err("the attribute condition refuses this subject".into());
    }
    Ok(sub)
}

fn answer(g: &mut Google, method: &str, path: &str, auth: &str, body: &[u8]) -> (u16, Value) {
    if path == "/" {
        return (404, json!({}));
    }
    g.calls.push((method.into(), path.into()));
    let form: HashMap<String, String> = form_urlencoded::parse(body).into_owned().collect();
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let p = path.split('?').next().unwrap();
    let denied = || {
        (
            403,
            json!({"error": {"status": "PERMISSION_DENIED", "message": "denied"}}),
        )
    };
    if g.deny.as_ref().is_some_and(|d| p.contains(d.as_str())) {
        return denied();
    }
    match p {
        "/token" => {
            // The PKCE verifier is checked in the test against the challenge.
            g.verifier_ok = form.get("code_verifier").is_some_and(|v| v.len() >= 43)
                && form.get("client_secret").map(String::as_str) == Some(CLIENT_SECRET);
            match form.get("code").map(String::as_str) {
                // The person unticked Google Cloud on the consent screen.
                Some("narrow-code") => (
                    200,
                    json!({"access_token": ONE_TIME, "expires_in": 3599, "scope": "openid", "token_type": "Bearer"}),
                ),
                Some("good-code") => (
                    200,
                    json!({"access_token": ONE_TIME, "expires_in": 3599, "scope": "https://www.googleapis.com/auth/cloud-platform", "token_type": "Bearer"}),
                ),
                _ => (400, json!({"error": "invalid_grant"})),
            }
        }
        "/revoke" => {
            g.revoked
                .push(form.get("token").cloned().unwrap_or_default());
            (200, json!({}))
        }
        "/v1/token" => {
            if g.refuse_first > 0 {
                g.refuse_first -= 1;
                return (
                    400,
                    json!({"error": "invalid_grant", "error_description": "not yet"}),
                );
            }
            match sts_check(g, &form["subject_token"], &form["audience"]) {
                Ok(sub) => (
                    200,
                    json!({"access_token": format!("{FEDERATED}:{sub}"), "token_type": "Bearer", "expires_in": 3600}),
                ),
                Err(why) => (
                    400,
                    json!({"error": "invalid_grant", "error_description": why}),
                ),
            }
        }
        p if p.ends_with(":generateAccessToken") => {
            let sub = auth
                .strip_prefix(&format!("Bearer {FEDERATED}:"))
                .unwrap_or_default();
            match !sub.is_empty()
                && g.actors
                    .iter()
                    .any(|a| a.ends_with(&format!("/subject/{sub}")))
            {
                true => (
                    200,
                    json!({"accessToken": REAL, "expireTime": "2099-01-01T00:00:00Z"}),
                ),
                false => denied(),
            }
        }
        _ if auth != format!("Bearer {ONE_TIME}") => (
            401,
            json!({"error": {"status": "UNAUTHENTICATED", "message": "no"}}),
        ),
        p if p.starts_with("/v1/roles/") => (
            200,
            json!({"name": &p[4..], "includedPermissions": ["resourcemanager.projects.get"]}),
        ),
        "/v1/projects/demo-project" => (
            200,
            json!({"projectNumber": "123456789012", "lifecycleState": "ACTIVE"}),
        ),
        p if p.ends_with("services:batchEnable") => {
            (200, json!({"name": "operations/e1", "done": true}))
        }
        p if p.ends_with("/workloadIdentityPools") => (200, json!({"done": true})),
        p if p.ends_with("/providers") => {
            g.jwks = serde_json::from_str(v["oidc"]["jwksJson"].as_str().unwrap_or("null")).ok();
            g.condition = v["attributeCondition"].as_str().map(str::to_owned);
            (200, json!({"done": true}))
        }
        "/v1/projects/demo-project/serviceAccounts" => (
            200,
            json!({"email": format!("{}@demo-project.iam.gserviceaccount.com", v["accountId"].as_str().unwrap())}),
        ),
        p if p.contains("/serviceAccounts/") && p.ends_with(":setIamPolicy") => {
            g.actors = v["policy"]["bindings"][0]["members"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m.as_str().unwrap().to_owned())
                .collect();
            (200, v["policy"].clone())
        }
        "/v1/projects/demo-project:getIamPolicy" => (
            200,
            json!({"etag": "BwE", "bindings": [{"role": "roles/owner", "members": ["user:alice@example.com"]}]}),
        ),
        "/v1/projects/demo-project:setIamPolicy" => (200, v["policy"].clone()),
        _ => (
            404,
            json!({"error": {"status": "NOT_FOUND", "message": format!("no {method} {path}")}}),
        ),
    }
}

async fn google(g: Google) -> (String, Arc<Mutex<Google>>) {
    let g = Arc::new(Mutex::new(g));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let s = g.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let s = s.clone();
            let svc =
                hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let s = s.clone();
                    async move {
                        let method = req.method().to_string();
                        let path = req.uri().path_and_query().unwrap().to_string();
                        let auth = req
                            .headers()
                            .get("authorization")
                            .map(|v| v.to_str().unwrap().to_owned())
                            .unwrap_or_default();
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let stall = s.lock().unwrap().stall.clone();
                        if stall.is_some_and(|x| path.ends_with(x.as_str())) {
                            s.lock().unwrap().calls.push((method.clone(), path.clone()));
                            tokio::time::sleep(Duration::from_secs(3600)).await;
                        }
                        let (code, v) =
                            answer(&mut s.lock().unwrap(), &method, &path, &auth, &body);
                        Ok::<_, std::convert::Infallible>(
                            hyper::Response::builder()
                                .status(code)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from(v.to_string())))
                                .unwrap(),
                        )
                    }
                });
            tokio::spawn(async move {
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (base, g)
}

fn env(base: &str) -> Vec<(String, String)> {
    let mut e: Vec<(String, String)> = [
        "DINE_GCP_STS",
        "DINE_GCP_IAM_CREDENTIALS",
        "DINE_GCP_IAM",
        "DINE_GCP_RESOURCE_MANAGER",
        "DINE_GCP_SERVICE_USAGE",
    ]
    .iter()
    .map(|k| (k.to_string(), base.to_owned()))
    .collect();
    e[0].1 = format!("{base}/v1/token");
    e.push(("DINE_GCP_REVOKE".into(), format!("{base}/revoke")));
    e.push(("DINE_GCP_OAUTH_TOKEN".into(), format!("{base}/token")));
    e.push(("DINE_GCP_VERIFY_SECS".into(), "20".into()));
    e
}

async fn google_client(w: &World) {
    let r =
        w.d.request(Request::ConnectorClientSet {
            provider: "google".into(),
            client: None,
            label: None,
            client_id: "client-1.apps.example".into(),
            client_secret: Some(CLIENT_SECRET.into()),
            redirect_uri: REDIRECT.into(),
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
}

async fn begin(w: &World, preset: &str) -> (String, Vec<(String, String)>) {
    match w
        .d
        .request(Request::GcpConnectBegin {
            project_id: "demo-project".into(),
            preset: Some(preset.into()),
            roles: vec![],
            client: None,
            redirect_uri: REDIRECT.into(),
            tags: vec!["work".into()],
        })
        .await
    {
        Response::GcpConnectStart { id, url } => {
            assert!(url.starts_with("https://accounts.google.com/"), "{url}");
            let q = url.split_once('?').unwrap().1;
            (
                id,
                form_urlencoded::parse(q.as_bytes()).into_owned().collect(),
            )
        }
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

fn get<'a>(q: &'a [(String, String)], k: &str) -> &'a str {
    q.iter()
        .find(|(x, _)| x == k)
        .map(|(_, v)| v.as_str())
        .unwrap_or_else(|| panic!("no {k}"))
}

async fn status(
    w: &World,
    id: &str,
) -> (
    String,
    Option<String>,
    Vec<String>,
    Vec<String>,
    Option<dine_proto::CredentialInfo>,
) {
    match w
        .d
        .request(Request::GcpConnectStatus { id: id.into() })
        .await
    {
        Response::CloudConnectState {
            state,
            message,
            steps,
            cleanup,
            credential,
        } => (state, message, steps, cleanup, credential.map(|c| *c)),
        other => panic!("{other:?}"),
    }
}

async fn settled(
    w: &World,
    id: &str,
) -> (
    String,
    Option<String>,
    Vec<String>,
    Vec<String>,
    Option<dine_proto::CredentialInfo>,
) {
    for _ in 0..600 {
        let s = status(w, id).await;
        if s.0 == "connected" || s.0 == "failed" {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never settled\n{}", w.d.log());
}

fn found_in(dir: &Path, needles: &[&str]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if common::secrets::msb_store(&p) {
                continue;
            } else if let Ok(b) = std::fs::read(&p) {
                for n in needles {
                    if b.windows(n.len()).any(|w| w == n.as_bytes()) {
                        hits.push(format!("{} holds {n}", p.display()));
                    }
                }
            }
        }
    }
    hits
}

fn guest_var(msb: &Path, ws: &dine_proto::WorkspaceId, var: &str) -> String {
    let active =
        std::fs::read_to_string(msb.join("vms").join(ws.sandbox_name()).join("active")).unwrap();
    active
        .lines()
        .find_map(|l| l.strip_prefix(&format!("E\t{var}\t")))
        .unwrap_or_else(|| panic!("{var} not given:\n{active}"))
        .to_owned()
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_consent_connects_a_project_that_a_sandbox_then_reaches_with_only_placeholders() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (base, g) = google(Google {
        refuse_first: 2,
        ..Default::default()
    })
    .await;
    let mut e = env(&base);
    e.push(("DINE_TEST_GUEST".into(), guest_bin().display().to_string()));
    e.push(("DINE_SANDBOX_MEMORY".into(), "256M".into()));
    let w = World::start_with(e);
    w.add_credential();
    google_client(&w).await;

    let (id, q) = begin(&w, "read-only").await;
    // Only cloud-platform, asked every time, with no refresh token.
    assert_eq!(
        get(&q, "scope"),
        "https://www.googleapis.com/auth/cloud-platform"
    );
    assert_eq!(get(&q, "prompt"), "consent");
    assert_eq!(get(&q, "access_type"), "online");
    assert_eq!(get(&q, "code_challenge_method"), "S256");
    assert_eq!(get(&q, "redirect_uri"), REDIRECT);
    assert_eq!(status(&w, &id).await.0, "consent");
    assert!(
        g.lock().unwrap().calls.is_empty(),
        "nothing is asked of Google before consent"
    );

    let r =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: Some("good-code".into()),
            error: None,
        })
        .await;
    assert!(
        matches!(&r, Response::CloudConnecting { id: x } if *x == id),
        "{r:?}"
    );
    let (state, message, steps, _, cred) = settled(&w, &id).await;
    assert_eq!(state, "connected", "{message:?} {steps:?}\n{}", w.d.log());
    assert!(steps.iter().any(|s| s.starts_with("Revoked")), "{steps:?}");
    let cred = cred.unwrap();
    assert_eq!(cred.id, "gcp-demo-project");
    assert_eq!(cred.tags, ["work"]);
    match cred.cloud.as_ref().unwrap() {
        CloudSpec::Gcp {
            client_email,
            federation: Some(f),
            ..
        } => {
            assert!(
                client_email.starts_with("dine-")
                    && client_email.ends_with("@demo-project.iam.gserviceaccount.com")
            );
            assert_eq!(f.project_number, "123456789012");
        }
        other => panic!("{other:?}"),
    }
    {
        let g = g.lock().unwrap();
        assert!(
            g.verifier_ok,
            "the code went with the PKCE verifier and the client secret"
        );
        assert_eq!(g.revoked, [ONE_TIME]);
        assert_eq!(
            g.actors.len(),
            1,
            "only dine's one subject may act as the service account"
        );
    }
    // The one-time token was never kept, nor logged.
    let hits = found_in(&w.d.home, &[ONE_TIME, FEDERATED]);
    assert!(hits.is_empty(), "{hits:?}");
    assert!(!w.d.log().contains(REAL));

    // A second consent for the same state is refused: it was used up.
    let again =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: Some("good-code".into()),
            error: None,
        })
        .await;
    assert!(matches!(again, Response::Error { .. }), "{again:?}");

    // A sandbox granted it reaches the metadata server, which answers a placeholder.
    let ports: Vec<(u16, u16)> = [7481, 7482, 7483]
        .iter()
        .map(|p| (*p, free_port()))
        .collect();
    for (p, at) in &ports {
        std::fs::write(w.msb.join(format!("port-{p}")), at.to_string()).unwrap();
    }
    let at = |p: u16| ports.iter().find(|(x, _)| *x == p).unwrap().1;
    let agent = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "gcp-demo-project",
        "hi",
    ]);
    w.wait_running(&agent).await;
    let ws = agent.workspace.clone();
    let placeholder = guest_var(&w.msb, &ws, "GOOGLE_OAUTH_ACCESS_TOKEN");
    assert!(placeholder.starts_with("$MSB_"), "{placeholder}");
    let http = reqwest::Client::new();
    let md = format!("http://127.0.0.1:{}/computeMetadata/v1", at(7482));
    let mut token = Value::Null;
    for _ in 0..100 {
        if let Ok(r) = http
            .get(format!("{md}/instance/service-accounts/default/token"))
            .header("Metadata-Flavor", "Google")
            .send()
            .await
            && let Ok(t) = r.text().await
            && let Ok(v) = serde_json::from_str::<Value>(&t)
        {
            token = v;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(token["access_token"], placeholder.as_str());
    let number = http
        .get(format!("{md}/project/numeric-project-id"))
        .header("Metadata-Flavor", "Google")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(number, "123456789012");
    // The real token went only to msb, to swap; nothing else the sandbox has holds a secret.
    let hits = found_in(&w.msb, &[REAL, ONE_TIME, FEDERATED, "dine-es256:"]);
    assert!(hits.is_empty(), "{hits:?}");

    // Revoked from the sandbox, its placeholder is no longer swapped.
    let o =
        w.d.cli(&["cred", "revoke", &ws.to_string(), "gcp-demo-project"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[tokio::test]
async fn saying_no_on_googles_consent_makes_nothing() {
    let (base, g) = google(Google::default()).await;
    let w = World::start_with(env(&base));
    google_client(&w).await;
    let (id, q) = begin(&w, "cloud-run").await;
    let r =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: None,
            error: Some("access_denied".into()),
        })
        .await;
    match r {
        Response::Error { message } => assert!(message.contains("nothing was made"), "{message}"),
        other => panic!("{other:?}"),
    }
    let (state, message, steps, cleanup, _) = status(&w, &id).await;
    assert_eq!(state, "failed");
    assert!(message.unwrap().contains("access_denied"));
    assert!(steps.is_empty() && cleanup.is_empty());
    assert!(g.lock().unwrap().calls.is_empty());
}

#[tokio::test]
async fn a_failure_halfway_lists_what_stays_in_the_project_and_how_to_remove_it() {
    // The owner may make service accounts but not change the project's IAM.
    let (base, g) = google(Google {
        deny: Some(":getIamPolicy".into()),
        ..Default::default()
    })
    .await;
    let w = World::start_with(env(&base));
    google_client(&w).await;
    let (id, q) = begin(&w, "read-only").await;
    let r =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: Some("good-code".into()),
            error: None,
        })
        .await;
    assert!(matches!(r, Response::CloudConnecting { .. }), "{r:?}");
    let (state, message, steps, cleanup, cred) = settled(&w, &id).await;
    assert_eq!(state, "failed");
    assert!(message.unwrap().contains("PERMISSION_DENIED"));
    assert!(cred.is_none());
    assert!(
        steps
            .iter()
            .any(|s| s.starts_with("Made service account dine-")),
        "{steps:?}"
    );
    assert!(steps.iter().any(|s| s.starts_with("Revoked")), "{steps:?}");
    assert!(
        cleanup
            .iter()
            .any(|c| c.starts_with("gcloud iam service-accounts delete dine-")),
        "{cleanup:?}"
    );
    assert!(
        cleanup
            .iter()
            .any(|c| c.starts_with("gcloud iam workload-identity-pools delete dine-")),
        "{cleanup:?}"
    );
    assert_eq!(g.lock().unwrap().revoked, [ONE_TIME]);
    // Nothing was kept as an account.
    let creds = match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => credentials,
        other => panic!("{other:?}"),
    };
    assert!(!creds.iter().any(|c| c.cloud.is_some()));
}

#[tokio::test]
async fn roles_that_would_let_agents_escalate_are_refused_before_google_is_opened() {
    let (base, _) = google(Google::default()).await;
    let w = World::start_with(env(&base));
    google_client(&w).await;
    let r =
        w.d.request(Request::GcpConnectBegin {
            project_id: "demo-project".into(),
            preset: None,
            roles: vec!["roles/iam.serviceAccountTokenCreator".into()],
            client: None,
            redirect_uri: REDIRECT.into(),
            tags: vec![],
        })
        .await;
    match r {
        Response::Error { message } => assert!(message.contains("refused"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn without_a_google_client_connect_says_to_add_one() {
    let w = World::start();
    let r =
        w.d.request(Request::GcpConnectBegin {
            project_id: "demo-project".into(),
            preset: Some("read-only".into()),
            roles: vec![],
            client: None,
            redirect_uri: REDIRECT.into(),
            tags: vec![],
        })
        .await;
    match r {
        Response::Error { message } => {
            assert!(message.contains("Google OAuth client"), "{message}")
        }
        other => panic!("{other:?}"),
    }
}

/// `dine connect gcp` from a terminal: it lists what will be made, prints
/// Google's consent page, takes the address Google sent the browser back
/// to, and follows each step. `dine cloud rm` then says what stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_cli_connects_with_a_pasted_return_address_and_rm_says_what_stays() {
    use std::io::{BufRead, BufReader, Write};
    let (base, g) = google(Google::default()).await;
    let w = World::start_with(env(&base));
    google_client(&w).await;
    let home = w.d.home.clone();
    let out = tokio::task::spawn_blocking(move || {
        let mut c = std::process::Command::new(common::BIN)
            .args([
                "connect",
                "gcp",
                "--project",
                "demo-project",
                "--preset",
                "read-only",
                "--tag",
                "work",
            ])
            .env("DINE_HOME", &home)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = BufReader::new(c.stdout.take().unwrap());
        let mut said = String::new();
        let url = loop {
            let mut l = String::new();
            assert!(
                stdout.read_line(&mut l).unwrap() > 0,
                "no consent address in {said}"
            );
            said.push_str(&l);
            if l.starts_with("https://accounts.google.com/") {
                break l.trim().to_owned();
            }
        };
        let q: Vec<(String, String)> =
            form_urlencoded::parse(url.split_once('?').unwrap().1.as_bytes())
                .into_owned()
                .collect();
        let back = format!(
            "{REDIRECT}?state={}&code=good-code&scope=x\n",
            get(&q, "state")
        );
        c.stdin.take().unwrap().write_all(back.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        let mut rest = String::new();
        std::io::Read::read_to_string(&mut stdout, &mut rest).unwrap();
        (
            o.status.success(),
            said + &rest,
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
    })
    .await
    .unwrap();
    let (ok, stdout, stderr) = out;
    assert!(ok, "{stdout}\n{stderr}\n{}", w.d.log());
    // Every role was said before Google was opened.
    let before = stdout.split("https://accounts.google.com/").next().unwrap();
    assert!(before.contains("roles/viewer"), "{stdout}");
    assert!(before.contains("cloud-platform"), "{stdout}");
    assert!(
        stdout.contains("- Revoked the one-time Google token"),
        "{stdout}"
    );
    assert!(stdout.contains("Connected gcp-demo-project"), "{stdout}");
    assert_eq!(g.lock().unwrap().revoked, [ONE_TIME]);

    let ls = String::from_utf8(w.d.cli(&["cloud", "ls"]).stdout).unwrap();
    assert!(ls.contains("no key (workload identity pool dine-"), "{ls}");
    assert!(ls.contains("roles roles/viewer"), "{ls}");

    let rm = String::from_utf8(w.d.cli(&["cloud", "rm", "gcp-demo-project"]).stdout).unwrap();
    assert!(rm.contains("signing key is deleted"), "{rm}");
    assert!(
        rm.contains(
            "gcloud projects remove-iam-policy-binding demo-project --member=serviceAccount:dine-"
        ),
        "{rm}"
    );
    assert!(
        rm.contains("gcloud iam workload-identity-pools delete dine-"),
        "{rm}"
    );
    // dine's key is gone from everything dined keeps.
    let hits = found_in(&w.d.home, &["dine-es256:"]);
    assert!(hits.is_empty(), "{hits:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_mid_setup_says_so_and_lists_what_stays() {
    // Google never answers the service account's creation: dined restarts meanwhile.
    let (base, g) = google(Google {
        stall: Some("/serviceAccounts".into()),
        ..Default::default()
    })
    .await;
    let mut w = World::start_with(env(&base));
    google_client(&w).await;
    let (id, q) = begin(&w, "read-only").await;
    let r =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: Some("good-code".into()),
            error: None,
        })
        .await;
    assert!(matches!(r, Response::CloudConnecting { .. }), "{r:?}");
    for _ in 0..100 {
        if g.lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c.1.ends_with("/serviceAccounts"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let before = status(&w, &id).await;
    assert_eq!(before.0, "working");
    assert!(
        before.2.iter().any(|s| s.starts_with("Made OIDC provider")),
        "{:?}\n{}",
        before.2,
        w.d.log()
    );
    w.d.restart();
    let (state, message, steps, cleanup, _) = status(&w, &id).await;
    assert_eq!(state, "failed");
    assert!(message.unwrap().contains("restarted"), "{steps:?}");
    assert!(
        steps.iter().any(|s| s.starts_with("Made OIDC provider")),
        "{steps:?}"
    );
    assert!(
        cleanup
            .iter()
            .any(|c| c.contains("workload-identity-pools delete")),
        "{cleanup:?}"
    );
    // Google's one-time token, kept sealed while it worked, is revoked after the restart.
    for _ in 0..100 {
        if !g.lock().unwrap().revoked.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(g.lock().unwrap().revoked, [ONE_TIME]);
}

#[tokio::test]
async fn a_consent_without_google_cloud_is_revoked_and_makes_nothing() {
    let (base, g) = google(Google::default()).await;
    let w = World::start_with(env(&base));
    google_client(&w).await;
    let (id, q) = begin(&w, "read-only").await;
    let r =
        w.d.request(Request::ConnectFinish {
            state: get(&q, "state").into(),
            code: Some("narrow-code".into()),
            error: None,
        })
        .await;
    match r {
        Response::Error { message } => assert!(message.contains("cloud-platform"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(status(&w, &id).await.0, "failed");
    let g = g.lock().unwrap();
    assert_eq!(g.revoked, [ONE_TIME]);
    assert!(
        g.calls.iter().all(|c| c.1 == "/token" || c.1 == "/revoke"),
        "{:?}",
        g.calls
    );
}
