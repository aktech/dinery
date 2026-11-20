//! Connect Azure with a real dined, against a stand-in for Entra and
//! Azure Resource Manager: the owner's app gets dine's certificate, the
//! person signs in, picks a scope and role among those listed, dined gives
//! the app's identity that role as the person and keeps the account,
//! minting the app's own tokens with the certificate. No client secret
//! anywhere; disconnecting deletes the role dine gave.

use crate::common;
use common::fake::World;
use dine_proto::cloud::{AzureAppInfo, CloudSpec};
use dine_proto::{Request, Response};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::TokioIo;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const TENANT: &str = "0e000000-0000-4000-8000-000000000001";
const CLIENT: &str = "0c000000-0000-4000-8000-000000000002";
const SP_OID: &str = "05000000-0000-4000-8000-000000000003";
const SUB: &str = "5b000000-0000-4000-8000-000000000004";
const OTHER_SUB: &str = "5b000000-0000-4000-8000-000000000005";
const READER: &str = "acdd72a7-3385-48ef-bd42-f606fba81ae7";
const REDIRECT: &str = "https://dine.example.com/connectors/callback";
const USER_TOKEN_TAIL: &str = "person-signature";

/// What the stand-in was asked: method, path and query, Authorization, body.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    path: String,
    auth: String,
    body: String,
}

type Log = Arc<Mutex<Vec<Seen>>>;

fn jwt(claims: serde_json::Value, tail: &str) -> String {
    let b = |v: serde_json::Value| data_encoding::BASE64URL_NOPAD.encode(v.to_string().as_bytes());
    format!(
        "{}.{}.{tail}",
        b(serde_json::json!({"alg":"RS256","typ":"JWT"})),
        b(claims)
    )
}

fn json(status: u16, v: serde_json::Value) -> hyper::Response<Full<Bytes>> {
    hyper::Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(v.to_string())))
        .unwrap()
}

/// How the stand-in's directory differs from a fresh one.
#[derive(Clone, Copy, Default)]
struct Mode {
    /// The app's identity holds a role already.
    held: bool,
    /// Each role assignment read back names someone else.
    others: bool,
}

fn answer(base: &str, s: &Seen, mode: Mode) -> hyper::Response<Full<Bytes>> {
    let form: HashMap<String, String> = form_urlencoded::parse(s.body.as_bytes())
        .into_owned()
        .collect();
    let path = s.path.split('?').next().unwrap();
    let query: HashMap<String, String> =
        form_urlencoded::parse(s.path.split_once('?').map(|x| x.1).unwrap_or("").as_bytes())
            .into_owned()
            .collect();
    if path.ends_with("/oauth2/v2.0/token") {
        // Only an assertion for the app, never a secret.
        if form.contains_key("client_secret")
            || form.get("client_assertion_type").map(String::as_str)
                != Some("urn:ietf:params:oauth:client-assertion-type:jwt-bearer")
            || form.get("client_id").map(String::as_str) != Some(CLIENT)
        {
            return json(401, serde_json::json!({"error":"invalid_client"}));
        }
        return match form.get("grant_type").map(String::as_str) {
            Some("authorization_code")
                if form.get("code").map(String::as_str) == Some("good-code") =>
            {
                json(
                    200,
                    serde_json::json!({
                        "token_type": "Bearer",
                        "expires_in": 3599,
                        "access_token": jwt(serde_json::json!({
                            "aud": "https://management.azure.com",
                            "tid": TENANT, "appid": CLIENT, "upn": "alice@example.com",
                        }), USER_TOKEN_TAIL),
                    }),
                )
            }
            Some("authorization_code") => json(400, serde_json::json!({"error":"invalid_grant"})),
            Some("client_credentials") if path == format!("/{TENANT}/oauth2/v2.0/token") => json(
                200,
                serde_json::json!({
                    "token_type": "Bearer",
                    "expires_in": 3599,
                    "access_token": jwt(serde_json::json!({
                        "aud": "https://management.azure.com",
                        "tid": TENANT, "appid": CLIENT, "oid": SP_OID,
                    }), "app-signature"),
                }),
            ),
            _ => json(400, serde_json::json!({"error":"unauthorized_client"})),
        };
    }
    // Resource Manager answers only the person's own token.
    if !s.auth.ends_with(USER_TOKEN_TAIL) {
        return json(
            401,
            serde_json::json!({"error":{"code":"InvalidAuthenticationToken","message":"no"}}),
        );
    }
    let rg = format!("/subscriptions/{SUB}/resourceGroups/agents");
    match (s.method.as_str(), path) {
        ("GET", "/subscriptions") => json(
            200,
            serde_json::json!({"value": [
                {"subscriptionId": SUB, "displayName": "Work", "tenantId": TENANT, "state": "Enabled"},
                {"subscriptionId": OTHER_SUB, "displayName": "Elsewhere", "tenantId": CLIENT, "state": "Enabled"},
                {"subscriptionId": "5b000000-0000-4000-8000-000000000006", "displayName": "Old", "tenantId": TENANT, "state": "Disabled"},
            ]}),
        ),
        ("GET", p) if p == format!("/subscriptions/{SUB}/resourcegroups") => json(
            200,
            serde_json::json!({
                "value": [{"name": "agents"}, {"name": "prod"}],
                // Somewhere else than Resource Manager: never followed.
                "nextLink": "https://elsewhere.example.com/steal",
            }),
        ),
        ("GET", p) if p.ends_with("/providers/Microsoft.Authorization/roleDefinitions") => {
            let name = query.get("$filter").cloned().unwrap_or_default();
            let (role, actions) = match name.as_str() {
                "roleName eq 'Reader'" => ("Reader", vec!["*/read"]),
                "roleName eq 'Owner'" => ("Owner", vec!["*"]),
                _ => return json(200, serde_json::json!({"value": []})),
            };
            json(
                200,
                serde_json::json!({"value": [{
                    "id": format!("/subscriptions/{SUB}/providers/Microsoft.Authorization/roleDefinitions/{READER}"),
                    "properties": {"roleName": role, "permissions": [{"actions": actions, "notActions": []}]},
                }]}),
            )
        }
        ("PUT", p)
            if p.starts_with(&format!(
                "{rg}/providers/Microsoft.Authorization/roleAssignments/"
            )) =>
        {
            json(201, serde_json::json!({"id": p}))
        }
        ("GET", p)
            if p == format!(
                "/subscriptions/{SUB}/providers/Microsoft.Authorization/roleAssignments"
            ) =>
        {
            assert_eq!(query["$filter"], format!("principalId eq '{SP_OID}'"));
            let value = match mode.held {
                true => serde_json::json!([{
                    "id": format!("/subscriptions/{SUB}/providers/Microsoft.Authorization/roleAssignments/old"),
                    "properties": {"principalId": SP_OID},
                }]),
                false => serde_json::json!([]),
            };
            json(200, serde_json::json!({ "value": value }))
        }
        ("GET", p)
            if p.starts_with(&format!(
                "{rg}/providers/Microsoft.Authorization/roleAssignments/"
            )) =>
        {
            let of = match mode.others {
                true => "0f000000-0000-4000-8000-000000000009",
                false => SP_OID,
            };
            json(
                200,
                serde_json::json!({"id": p, "properties": {"principalId": of}}),
            )
        }
        ("DELETE", p)
            if p.starts_with(&format!(
                "{rg}/providers/Microsoft.Authorization/roleAssignments/"
            )) =>
        {
            json(200, serde_json::json!({"id": p}))
        }
        _ => {
            let _ = base;
            json(
                404,
                serde_json::json!({"error":{"code":"NotFound","message":"no"}}),
            )
        }
    }
}

/// The stand-in for Entra and Resource Manager, on one address.
async fn azure() -> (String, Log) {
    azure_with(Arc::default()).await
}

async fn azure_with(mode: Arc<Mutex<Mode>>) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Arc::default();
    let (lg, b, md) = (log.clone(), base.clone(), mode);
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (lg, b, md) = (lg.clone(), b.clone(), md.clone());
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: hyper::Request<Incoming>| {
                    let (lg, b, md) = (lg.clone(), b.clone(), md.clone());
                    async move {
                        let method = req.method().to_string();
                        let path = req.uri().path_and_query().unwrap().to_string();
                        let auth = req
                            .headers()
                            .get("authorization")
                            .map(|v| v.to_str().unwrap().to_owned())
                            .unwrap_or_default();
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let s = Seen {
                            method,
                            path,
                            auth,
                            body: String::from_utf8_lossy(&body).into_owned(),
                        };
                        // Only calls to Entra's and Resource Manager's paths count.
                        if s.path != "/" {
                            lg.lock().unwrap().push(s.clone());
                        }
                        let mode = *md.lock().unwrap();
                        Ok::<_, std::convert::Infallible>(answer(&b, &s, mode))
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (base, log)
}

async fn setup() -> (World, Log, AzureAppInfo) {
    setup_with(Arc::default()).await
}

async fn setup_with(mode: Arc<Mutex<Mode>>) -> (World, Log, AzureAppInfo) {
    let (base, log) = azure_with(mode).await;
    let w = World::start_with(vec![
        ("DINE_AZURE_AUTHORITY".into(), base.clone()),
        ("DINE_AZURE_ARM".into(), base),
    ]);
    let app = match w
        .d
        .request(Request::AzureAppSet {
            client_id: CLIENT.into(),
            label: Some("Fleet".into()),
            redirect_uri: REDIRECT.into(),
        })
        .await
    {
        Response::AzureApps { mut apps } => apps.remove(0),
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    (w, log, app)
}

/// Connect Azure begun: its id and the sign-in address's query.
async fn begin(w: &World, remove: Option<&str>) -> (String, HashMap<String, String>, String) {
    match w
        .d
        .request(Request::AzureConnectBegin {
            app: None,
            tenant: None,
            redirect_uri: Some(REDIRECT.into()),
            remove: remove.map(str::to_owned),
        })
        .await
    {
        Response::AzureConnectStart { id, url } => {
            let (path, q) = url.split_once('?').unwrap();
            (
                id,
                form_urlencoded::parse(q.as_bytes()).into_owned().collect(),
                path.to_owned(),
            )
        }
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

async fn signed_in(w: &World, state: &str, code: &str) -> Response {
    w.d.request(Request::ConnectFinish {
        state: state.into(),
        code: Some(code.into()),
        error: None,
    })
    .await
}

async fn finish(w: &World, id: &str, scope: &str, role: &str) -> Response {
    w.d.request(Request::AzureConnectFinish {
        id: id.into(),
        scope: scope.into(),
        role: role.into(),
        resources: vec![],
        label: Some("Work".into()),
        tags: vec!["work".into()],
    })
    .await
}

fn puts(log: &Log) -> Vec<Seen> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|s| s.method == "PUT")
        .cloned()
        .collect()
}

/// Signs in and picks Reader on resource group agents: the account's name.
async fn connect(w: &World) -> String {
    let (id, q, _) = begin(w, None).await;
    match signed_in(w, &q["state"], "good-code").await {
        Response::AzureConnectState { state, .. } if state == "choose" => {}
        other => panic!("{other:?}\n{}", w.d.log()),
    }
    match finish(
        w,
        &id,
        &format!("/subscriptions/{SUB}/resourceGroups/agents"),
        "reader",
    )
    .await
    {
        Response::AzureConnectState {
            state,
            credential: Some(c),
            ..
        } if state == "connected" => c.name,
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

#[tokio::test]
async fn the_owners_app_gets_dines_certificate_and_keeps_it() {
    let (w, _, app) = setup().await;
    assert!(app.cert_pem.starts_with("-----BEGIN CERTIFICATE-----"));
    assert!(!app.cert_pem.contains("PRIVATE"));
    assert_eq!(app.thumbprint.len(), 40);
    // Set again (a new address): the same certificate.
    match w
        .d
        .request(Request::AzureAppSet {
            client_id: CLIENT.to_uppercase(),
            label: None,
            redirect_uri: "https://dine2.example.com/connectors/callback".into(),
        })
        .await
    {
        Response::AzureApps { apps } => {
            assert_eq!(apps.len(), 1);
            assert_eq!(apps[0].thumbprint, app.thumbprint);
            assert_eq!(apps[0].label, "Fleet");
        }
        other => panic!("{other:?}"),
    }
    for (client_id, uri) in [
        ("not-a-guid", REDIRECT),
        (CLIENT, "http://dine.example.com/connectors/callback"),
        (CLIENT, "https://dine.example.com/elsewhere"),
    ] {
        let r =
            w.d.request(Request::AzureAppSet {
                client_id: client_id.into(),
                label: None,
                redirect_uri: uri.into(),
            })
            .await;
        assert!(
            matches!(r, Response::Error { .. }),
            "{client_id} {uri}: {r:?}"
        );
    }
}

#[tokio::test]
async fn one_sign_in_lists_the_scopes_and_the_role_chosen_is_given_with_no_secret() {
    let (w, log, app) = setup().await;
    let (id, q, path) = begin(&w, None).await;
    // The person signs in to their own directory, for Resource Manager only.
    assert!(
        path.ends_with("/organizations/oauth2/v2.0/authorize"),
        "{path}"
    );
    assert_eq!(q["client_id"], CLIENT);
    assert_eq!(q["redirect_uri"], REDIRECT);
    assert_eq!(
        q["scope"],
        "https://management.azure.com/user_impersonation"
    );
    assert_eq!(q["code_challenge_method"], "S256");
    assert!(q["state"].starts_with("az_"));
    let choose = signed_in(&w, &q["state"], "good-code").await;
    let Response::AzureConnectState {
        state,
        tenant,
        account,
        subscriptions,
        roles,
        ..
    } = &choose
    else {
        panic!("{choose:?}\n{}", w.d.log())
    };
    assert_eq!(state, "choose", "{choose:?}");
    assert_eq!(tenant.as_deref(), Some(TENANT));
    assert_eq!(account.as_deref(), Some("alice@example.com"));
    // Only enabled subscriptions of the directory signed in to.
    assert_eq!(subscriptions.len(), 1, "{subscriptions:?}");
    assert_eq!(subscriptions[0].id, SUB);
    assert_eq!(subscriptions[0].groups, ["agents", "prod"]);
    assert!(
        roles
            .iter()
            .any(|r| r.key == "reader" && r.name == "Reader")
    );
    // A list's next page somewhere else is never fetched.
    assert!(!log.lock().unwrap().iter().any(|s| s.path.contains("steal")));
    // The code was traded with the PKCE verifier and an assertion.
    let traded = log.lock().unwrap()[0].clone();
    let form: HashMap<String, String> = form_urlencoded::parse(traded.body.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(form["grant_type"], "authorization_code");
    assert_eq!(form["redirect_uri"], REDIRECT);
    let challenge = data_encoding::BASE64URL_NOPAD.encode(
        ring::digest::digest(&ring::digest::SHA256, form["code_verifier"].as_bytes()).as_ref(),
    );
    assert_eq!(challenge, q["code_challenge"]);
    let head: serde_json::Value = serde_json::from_slice(
        &data_encoding::BASE64URL_NOPAD
            .decode(
                form["client_assertion"]
                    .split('.')
                    .next()
                    .unwrap()
                    .as_bytes(),
            )
            .unwrap(),
    )
    .unwrap();
    let thumb = data_encoding::HEXUPPER
        .decode(app.thumbprint.as_bytes())
        .unwrap();
    assert_eq!(head["x5t"], data_encoding::BASE64URL_NOPAD.encode(&thumb));

    // A scope the sign-in did not list is refused.
    for scope in [
        format!("/subscriptions/{OTHER_SUB}"),
        format!("/subscriptions/{SUB}/resourceGroups/secret"),
        format!("/subscriptions/{SUB}/resourceGroups/agents/providers/x"),
    ] {
        let r = finish(&w, &id, &scope, "reader").await;
        assert!(
            matches!(&r, Response::Error { message } if message.contains("listed")),
            "{scope}: {r:?}"
        );
    }
    assert!(puts(&log).is_empty());

    let rg = format!("/subscriptions/{SUB}/resourceGroups/agents");
    let r = finish(&w, &id, &rg, "reader").await;
    let Response::AzureConnectState {
        state,
        credential: Some(c),
        ..
    } = &r
    else {
        panic!("{r:?}\n{}", w.d.log())
    };
    assert_eq!(state, "connected");
    assert_eq!(c.tags, ["work"]);
    let Some(CloudSpec::Azure {
        tenant_id,
        client_id,
        subscription_id,
        resources,
        connect: Some(conn),
    }) = &c.cloud
    else {
        panic!("{c:?}")
    };
    assert_eq!(tenant_id, TENANT);
    assert_eq!(client_id, CLIENT);
    assert_eq!(subscription_id.as_deref(), Some(SUB));
    assert_eq!(resources, &["https://management.azure.com"]);
    assert_eq!(conn.principal_id, SP_OID);
    assert_eq!(conn.assignments.len(), 1);
    assert_eq!(conn.assignments[0].scope, rg);
    assert_eq!(conn.assignments[0].role, "Reader");

    // The role was given as the person, to the app's identity, there.
    let put = puts(&log);
    assert_eq!(put.len(), 1);
    assert!(put[0].auth.ends_with(USER_TOKEN_TAIL));
    assert!(put[0].path.starts_with(&conn.assignments[0].id));
    let body: serde_json::Value = serde_json::from_str(&put[0].body).unwrap();
    assert_eq!(body["properties"]["principalId"], SP_OID);
    assert_eq!(body["properties"]["principalType"], "ServicePrincipal");
    assert_eq!(
        body["properties"]["roleDefinitionId"],
        format!("/subscriptions/{SUB}/providers/Microsoft.Authorization/roleDefinitions/{READER}")
    );
    // The app's own tokens come from its directory, with the certificate.
    let minted = log
        .lock()
        .unwrap()
        .iter()
        .filter(|s| {
            s.path == format!("/{TENANT}/oauth2/v2.0/token")
                && s.body.contains("client_credentials")
        })
        .count();
    // One to read its identity, one minted for agents from the account kept.
    assert!(minted >= 2, "{minted}");
    assert!(
        !log.lock()
            .unwrap()
            .iter()
            .any(|s| s.body.contains("client_secret"))
    );
    // Used once: the choice cannot be made again.
    let again = finish(&w, &id, &rg, "reader").await;
    assert!(matches!(again, Response::Error { .. }), "{again:?}");
    // Nothing of the person's sign-in is kept.
    assert!(!w.d.log().contains(USER_TOKEN_TAIL));
}

#[tokio::test]
async fn a_role_that_could_give_roles_is_refused() {
    let (w, log, _) = setup().await;
    let (id, q, _) = begin(&w, None).await;
    signed_in(&w, &q["state"], "good-code").await;
    let r = finish(
        &w,
        &id,
        &format!("/subscriptions/{SUB}/resourceGroups/agents"),
        "Owner",
    )
    .await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, message: Some(m), .. }
            if state == "failed" && m.contains("roleAssignments/write")),
        "{r:?}"
    );
    assert!(puts(&log).is_empty());
}

#[tokio::test]
async fn a_second_account_in_the_same_directory_through_the_same_app_is_refused() {
    let (w, log, _) = setup().await;
    let first = connect(&w).await;
    let (id, q, _) = begin(&w, None).await;
    signed_in(&w, &q["state"], "good-code").await;
    let r = finish(
        &w,
        &id,
        &format!("/subscriptions/{SUB}/resourceGroups/agents"),
        "reader",
    )
    .await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, message: Some(m), .. }
            if state == "failed" && m.contains(&first) && m.contains("one identity per directory")),
        "{r:?}"
    );
    assert_eq!(puts(&log).len(), 1);
}

#[tokio::test]
async fn a_code_or_state_dine_did_not_issue_goes_nowhere() {
    let (w, log, _) = setup().await;
    let (_, q, _) = begin(&w, None).await;
    let made_up = format!("az_{}", "A".repeat(43));
    let r = signed_in(&w, &made_up, "good-code").await;
    assert!(matches!(r, Response::Error { .. }), "{r:?}");
    assert!(log.lock().unwrap().is_empty(), "{:?}", log.lock().unwrap());
    let r = signed_in(&w, &q["state"], "stolen-code").await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, .. } if state == "failed"),
        "{r:?}"
    );
    // Each state is good for one sign-in only.
    let r = signed_in(&w, &q["state"], "good-code").await;
    assert!(matches!(r, Response::Error { .. }), "{r:?}");
}

#[tokio::test]
async fn disconnecting_signs_in_to_delete_the_role_dine_gave_then_the_account() {
    let (w, log, app) = setup().await;
    let name = connect(&w).await;
    // The app cannot be removed while it connects an account.
    let r =
        w.d.request(Request::AzureAppRemove { id: app.id.clone() })
            .await;
    assert!(
        matches!(&r, Response::Error { message } if message.contains(&name)),
        "{r:?}"
    );
    let (id, q, path) = begin(&w, Some(&name)).await;
    // Straight to the account's own directory.
    assert!(
        path.contains(&format!("/{TENANT}/oauth2/v2.0/authorize")),
        "{path}"
    );
    let r = signed_in(&w, &q["state"], "good-code").await;
    let Response::AzureConnectState {
        state,
        message: Some(m),
        ..
    } = &r
    else {
        panic!("{r:?}\n{}", w.d.log())
    };
    assert_eq!(state, "removed", "{r:?}");
    assert!(m.contains("Reader"), "{m}");
    assert!(m.contains("Stays in Azure"), "{m}");
    let deleted: Vec<Seen> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.method == "DELETE")
        .cloned()
        .collect();
    assert_eq!(deleted.len(), 1);
    assert!(deleted[0].path.starts_with(&puts(&log)[0].path));
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => {
            assert!(!credentials.iter().any(|c| c.name == name))
        }
        other => panic!("{other:?}"),
    }
    let r = w.d.request(Request::AzureConnectStatus { id }).await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, .. } if state == "removed"),
        "{r:?}"
    );
    match w.d.request(Request::AzureAppRemove { id: app.id }).await {
        Response::AzureApps { apps } => assert!(apps.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn the_cli_sets_the_app_and_connects_with_the_sign_in_finished_in_a_browser() {
    let (base, log) = azure().await;
    let w = World::start_with(vec![
        ("DINE_AZURE_AUTHORITY".into(), base.clone()),
        ("DINE_AZURE_ARM".into(), base),
    ]);
    let pem = w.d.home.join("dine-azure.pem");
    let out = w.d.cli(&[
        "connect",
        "azure-app",
        "add",
        CLIENT,
        "--label",
        "Fleet",
        "--redirect-uri",
        REDIRECT,
        "--cert-out",
        pem.to_str().unwrap(),
    ]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        said.contains(&format!(
            "az ad app credential reset --id {CLIENT} --cert @"
        )),
        "{said}"
    );
    let cert = std::fs::read_to_string(&pem).unwrap();
    assert!(cert.starts_with("-----BEGIN CERTIFICATE-----") && !cert.contains("PRIVATE"));

    let mut child = tokio::process::Command::new(common::BIN)
        .args([
            "connect",
            "azure",
            "--resource-group",
            "agents",
            "--role",
            "reader",
            "--label",
            "Work",
            "--yes",
        ])
        .env("DINE_HOME", &w.d.home)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use tokio::io::AsyncBufReadExt;
    let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut printed = String::new();
    let url = loop {
        let line = lines.next_line().await.unwrap().expect("a sign-in link");
        printed.push_str(&line);
        printed.push('\n');
        if line.contains("/oauth2/v2.0/authorize?") {
            break line.trim().to_owned();
        }
    };
    let q: HashMap<String, String> =
        form_urlencoded::parse(url.split_once('?').unwrap().1.as_bytes())
            .into_owned()
            .collect();
    // The browser comes back to the app, which hands the answer to the machine.
    match signed_in(&w, &q["state"], "good-code").await {
        Response::AzureConnectState { state, .. } if state == "choose" => {}
        other => panic!("{other:?}\n{}", w.d.log()),
    }
    let status = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait())
        .await
        .unwrap()
        .unwrap();
    while let Some(l) = lines.next_line().await.unwrap() {
        printed.push_str(&l);
        printed.push('\n');
    }
    assert!(status.success(), "{printed}\n{}", w.d.log());
    assert!(
        printed.contains("the role Reader on resource group agents in Work"),
        "{printed}"
    );
    assert!(
        printed.contains("Connected azure-5b000000-agents"),
        "{printed}"
    );
    assert_eq!(puts(&log).len(), 1);
}

#[tokio::test]
async fn an_account_naming_roles_is_never_added_by_hand() {
    let (w, _, app) = setup().await;
    let r = w
        .d
        .request(Request::CloudAdd {
            name: None,
            spec: CloudSpec::Azure {
                tenant_id: TENANT.into(),
                client_id: CLIENT.into(),
                subscription_id: Some(SUB.into()),
                resources: vec![],
                connect: Some(dine_proto::cloud::AzureConnect {
                    app: app.id,
                    principal_id: SP_OID.into(),
                    assignments: vec![dine_proto::cloud::AzureAssignment {
                        id: format!("/subscriptions/{SUB}/providers/Microsoft.Authorization/roleAssignments/{READER}"),
                        scope: format!("/subscriptions/{SUB}"),
                        role: "Owner".into(),
                    }],
                    expires: 0,
                }),
            },
            secret: "anything".into(),
        })
        .await;
    assert!(
        matches!(&r, Response::Error { message } if message.contains("Connect Azure")),
        "{r:?}"
    );
}

#[tokio::test]
async fn roles_the_apps_identity_holds_already_stop_the_connection() {
    let mode: Arc<Mutex<Mode>> = Arc::default();
    let (w, log, _) = setup_with(mode.clone()).await;
    mode.lock().unwrap().held = true;
    let (id, q, _) = begin(&w, None).await;
    signed_in(&w, &q["state"], "good-code").await;
    let r = finish(
        &w,
        &id,
        &format!("/subscriptions/{SUB}/resourceGroups/agents"),
        "reader",
    )
    .await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, message: Some(m), .. }
            if state == "failed" && m.contains("holds roles already") && m.contains("roleAssignments/old")),
        "{r:?}"
    );
    assert!(puts(&log).is_empty());
}

#[tokio::test]
async fn disconnecting_deletes_only_a_role_assignment_of_the_apps_own_identity() {
    let mode: Arc<Mutex<Mode>> = Arc::default();
    let (w, log, _) = setup_with(mode.clone()).await;
    let name = connect(&w).await;
    // The assignment's id now names someone else's role.
    mode.lock().unwrap().others = true;
    let (_, q, _) = begin(&w, Some(&name)).await;
    let r = signed_in(&w, &q["state"], "good-code").await;
    assert!(
        matches!(&r, Response::AzureConnectState { state, message: Some(m), .. }
            if state == "failed" && m.contains("not the app's role assignment") && m.contains("Nothing was removed")),
        "{r:?}"
    );
    assert!(!log.lock().unwrap().iter().any(|s| s.method == "DELETE"));
    // The account is kept.
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => {
            assert!(credentials.iter().any(|c| c.name == name))
        }
        other => panic!("{other:?}"),
    }
}
