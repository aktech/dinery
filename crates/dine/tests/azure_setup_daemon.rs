//! Set up Azure once, in the app: the owner signs in to Microsoft (device
//! code, Microsoft's public Graph Command Line Tools client), consenting to
//! one Graph permission shown first; dined makes the fleet's multi-tenant
//! Entra app with its certificate (no secret) and the app's redirect, keeps
//! it as `dine connect azure-app add` does, and drops the Graph token.
//! Against stand-ins for Entra and Microsoft Graph.

use crate::common;
use common::fake::World;
use dine_proto::{Request, Response};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::TokioIo;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

const TENANT: &str = "0e000000-0000-4000-8000-000000000001";
const GRAPH_CLI: &str = "14d82eec-204b-4c2f-b7e8-296a70dab67e";
const NEW_APP: &str = "0a000000-0000-4000-8000-0000000000aa";
const REDIRECT: &str = "https://dine.example.com/connectors/callback";
const GRAPH_TAIL: &str = "graph-signature";

#[derive(Clone, Debug)]
struct Seen {
    method: String,
    path: String,
    auth: String,
    body: String,
}

type Log = Arc<Mutex<Vec<Seen>>>;

#[derive(Clone, Copy, Default)]
struct Mode {
    /// Graph turns the app down.
    refuse: bool,
    /// The token is for another client than Graph Command Line Tools.
    other_client: bool,
    /// The token does not carry the permission asked for.
    no_scope: bool,
}

fn json(status: u16, v: serde_json::Value) -> hyper::Response<Full<Bytes>> {
    hyper::Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(v.to_string())))
        .unwrap()
}

fn graph_token(mode: Mode) -> String {
    let b = |v: serde_json::Value| data_encoding::BASE64URL_NOPAD.encode(v.to_string().as_bytes());
    format!(
        "{}.{}.{GRAPH_TAIL}",
        b(serde_json::json!({"alg":"RS256","typ":"JWT"})),
        b(serde_json::json!({
            "aud": "https://graph.microsoft.com",
            "tid": TENANT,
            "appid": if mode.other_client { "0c000000-0000-4000-8000-000000000002" } else { GRAPH_CLI },
            "upn": "alice@example.com",
            "scp": if mode.no_scope { "User.Read" } else { "AppRegistration.Create Application.ReadWrite.All User.Read" },
        }))
    )
}

fn answer(s: &Seen, polls: &Mutex<u32>, mode: Mode) -> hyper::Response<Full<Bytes>> {
    let form: HashMap<String, String> = form_urlencoded::parse(s.body.as_bytes())
        .into_owned()
        .collect();
    let path = s.path.split('?').next().unwrap();
    if path.ends_with("/oauth2/v2.0/devicecode") {
        assert_eq!(form["client_id"], GRAPH_CLI);
        return json(
            200,
            serde_json::json!({
                "device_code": "device-code-secret",
                "user_code": "ABCD1234",
                "verification_uri": "https://login.microsoft.com/device",
                "expires_in": 900,
                "interval": 1,
            }),
        );
    }
    if path.ends_with("/oauth2/v2.0/token") {
        assert_eq!(form["client_id"], GRAPH_CLI);
        assert_eq!(
            form["grant_type"],
            "urn:ietf:params:oauth:grant-type:device_code"
        );
        assert_eq!(form["device_code"], "device-code-secret");
        // The person signs in on the second ask.
        let mut n = polls.lock().unwrap();
        *n += 1;
        if *n < 2 {
            return json(400, serde_json::json!({"error": "authorization_pending"}));
        }
        return json(
            200,
            serde_json::json!({"token_type":"Bearer","expires_in":3599,"access_token": graph_token(mode)}),
        );
    }
    if s.method == "POST" && path == "/v1.0/applications" {
        if !s.auth.ends_with(GRAPH_TAIL) {
            return json(
                401,
                serde_json::json!({"error":{"code":"InvalidAuthenticationToken","message":"no"}}),
            );
        }
        if mode.refuse {
            return json(
                403,
                serde_json::json!({"error":{"code":"Authorization_RequestDenied","message":"Insufficient privileges to complete the operation."}}),
            );
        }
        let body: serde_json::Value = serde_json::from_str(&s.body).unwrap();
        return json(
            201,
            serde_json::json!({
                "id": "0b000000-0000-4000-8000-0000000000bb",
                "appId": NEW_APP,
                "displayName": body["displayName"],
                "keyCredentials": body["keyCredentials"],
                "passwordCredentials": [],
            }),
        );
    }
    json(
        404,
        serde_json::json!({"error":{"code":"NotFound","message":"no"}}),
    )
}

async fn microsoft(mode: Mode) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Arc::default();
    let polls: Arc<Mutex<u32>> = Arc::default();
    let lg = log.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (lg, polls) = (lg.clone(), polls.clone());
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: hyper::Request<Incoming>| {
                    let (lg, polls) = (lg.clone(), polls.clone());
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
                        // Only calls to Entra's and Graph's paths count.
                        if s.path != "/" {
                            lg.lock().unwrap().push(s.clone());
                        }
                        Ok::<_, std::convert::Infallible>(answer(&s, &polls, mode))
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

async fn world(mode: Mode) -> (World, Log) {
    let (base, log) = microsoft(mode).await;
    let w = World::start_with(vec![
        ("DINE_AZURE_AUTHORITY".into(), base.clone()),
        ("DINE_AZURE_GRAPH".into(), base),
    ]);
    (w, log)
}

async fn begin(w: &World, permission: &str) -> Response {
    begin_in(w, permission, None).await
}

async fn begin_in(w: &World, permission: &str, tenant: Option<&str>) -> Response {
    w.d.request(Request::AzureSetupBegin {
        permission: permission.into(),
        tenant: tenant.map(str::to_owned),
        label: Some("Fleet".into()),
        redirect_uri: REDIRECT.into(),
    })
    .await
}

/// Asks until the setup is no longer waiting for the sign-in.
async fn settled(w: &World, id: &str) -> Response {
    for _ in 0..200 {
        let r =
            w.d.request(Request::AzureSetupStatus { id: id.into() })
                .await;
        match &r {
            Response::AzureSetupState { state, .. } if state == "waiting" => {
                tokio::time::sleep(Duration::from_millis(100)).await
            }
            _ => return r,
        }
    }
    panic!("still waiting\n{}", w.d.log())
}

#[tokio::test]
async fn one_sign_in_makes_the_fleets_app_with_dines_certificate_and_no_secret() {
    let (w, log) = world(Mode::default()).await;
    let r = begin(&w, "create").await;
    let Response::AzureSetupStart {
        id,
        user_code,
        verification_uri,
        scope,
        ..
    } = r
    else {
        panic!("{r:?}\n{}", w.d.log())
    };
    assert_eq!(user_code, "ABCD1234");
    assert_eq!(verification_uri, "https://login.microsoft.com/device");
    // The one permission asked for, said before the person signs in.
    assert_eq!(scope, "https://graph.microsoft.com/AppRegistration.Create");
    let asked: HashMap<String, String> =
        form_urlencoded::parse(log.lock().unwrap()[0].body.as_bytes())
            .into_owned()
            .collect();
    assert_eq!(asked["scope"], scope);
    assert!(!asked["scope"].contains("offline_access"));

    let r = settled(&w, &id).await;
    let Response::AzureSetupState {
        state,
        app: Some(app),
        account,
        tenant,
        ..
    } = &r
    else {
        panic!("{r:?}\n{}", w.d.log())
    };
    assert_eq!(state, "done");
    // Who made it, and where, is said.
    assert_eq!(account.as_deref(), Some("alice@example.com"));
    assert_eq!(tenant.as_deref(), Some(TENANT));
    assert_eq!(app.client_id, NEW_APP);
    assert_eq!(app.label, "Fleet");
    assert_eq!(app.redirect_uri, REDIRECT);

    // What Graph was asked to make: multi-tenant, the app's redirect,
    // dine's certificate as its only credential.
    let made = log
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.path == "/v1.0/applications")
        .cloned()
        .unwrap();
    assert!(made.auth.ends_with(GRAPH_TAIL));
    let body: serde_json::Value = serde_json::from_str(&made.body).unwrap();
    assert_eq!(body["signInAudience"], "AzureADMultipleOrgs");
    assert_eq!(body["web"]["redirectUris"], serde_json::json!([REDIRECT]));
    assert!(
        body.get("passwordCredentials")
            .is_none_or(|p| p == &serde_json::json!([]))
    );
    let keys = body["keyCredentials"].as_array().unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0]["type"], "AsymmetricX509Cert");
    assert_eq!(keys[0]["usage"], "Verify");
    let der: Vec<u8> = rustls::pki_types::pem::PemObject::from_pem_slice(app.cert_pem.as_bytes())
        .map(|c: rustls::pki_types::CertificateDer| c.to_vec())
        .unwrap();
    assert_eq!(keys[0]["key"], data_encoding::BASE64.encode(&der));
    assert!(!made.body.contains("PRIVATE"));

    // Kept as `dine connect azure-app add` keeps it.
    match w.d.request(Request::AzureAppList).await {
        Response::AzureApps { apps } => {
            assert_eq!(apps.len(), 1);
            assert_eq!(apps[0].client_id, NEW_APP);
            assert_eq!(apps[0].thumbprint, app.thumbprint);
        }
        other => panic!("{other:?}"),
    }
    // The Graph token and the device code never reach the log.
    let logged = w.d.log();
    assert!(!logged.contains(GRAPH_TAIL));
    assert!(!logged.contains("device-code-secret"));
}

#[tokio::test]
async fn graph_refusing_the_app_keeps_nothing_and_says_why() {
    let (w, _) = world(Mode {
        refuse: true,
        ..Mode::default()
    })
    .await;
    let Response::AzureSetupStart { id, .. } = begin(&w, "create").await else {
        panic!()
    };
    let r = settled(&w, &id).await;
    assert!(
        matches!(&r, Response::AzureSetupState { state, message: Some(m), app: None, .. }
            if state == "failed" && m.contains("Authorization_RequestDenied") && m.contains("Application.ReadWrite.All")),
        "{r:?}"
    );
    match w.d.request(Request::AzureAppList).await {
        Response::AzureApps { apps } => assert!(apps.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn only_the_two_permissions_shown_may_be_asked_for() {
    let (w, log) = world(Mode::default()).await;
    match begin(&w, "all").await {
        Response::AzureSetupStart { scope, .. } => {
            assert_eq!(
                scope,
                "https://graph.microsoft.com/Application.ReadWrite.All"
            )
        }
        other => panic!("{other:?}"),
    }
    let before = log.lock().unwrap().len();
    let r = begin(&w, "https://graph.microsoft.com/Directory.ReadWrite.All").await;
    assert!(matches!(r, Response::Error { .. }), "{r:?}");
    let r =
        w.d.request(Request::AzureSetupBegin {
            permission: "create".into(),
            tenant: None,
            label: None,
            redirect_uri: "http://dine.example.com/connectors/callback".into(),
        })
        .await;
    assert!(matches!(r, Response::Error { .. }), "{r:?}");
    assert_eq!(log.lock().unwrap().len(), before);
}

fn made_any(log: &Log) -> bool {
    log.lock()
        .unwrap()
        .iter()
        .any(|s| s.path == "/v1.0/applications")
}

#[tokio::test]
async fn a_sign_in_for_another_client_or_without_the_permission_makes_nothing() {
    for mode in [
        Mode {
            other_client: true,
            ..Mode::default()
        },
        Mode {
            no_scope: true,
            ..Mode::default()
        },
    ] {
        let (w, log) = world(mode).await;
        let Response::AzureSetupStart { id, .. } = begin(&w, "create").await else {
            panic!()
        };
        let r = settled(&w, &id).await;
        assert!(
            matches!(&r, Response::AzureSetupState { state, app: None, .. } if state == "failed"),
            "{r:?}"
        );
        assert!(!made_any(&log));
    }
}

#[tokio::test]
async fn signing_in_to_another_directory_than_the_one_named_makes_nothing() {
    let (w, log) = world(Mode::default()).await;
    let Response::AzureSetupStart { id, .. } =
        begin_in(&w, "create", Some("0e000000-0000-4000-8000-0000000000ee")).await
    else {
        panic!()
    };
    let r = settled(&w, &id).await;
    assert!(
        matches!(&r, Response::AzureSetupState { state, message: Some(m), .. }
            if state == "failed" && m.contains("another directory")),
        "{r:?}"
    );
    assert!(!made_any(&log));
}

#[tokio::test]
async fn cancelling_stops_the_sign_in_and_one_setup_runs_at_a_time() {
    let (w, log) = world(Mode::default()).await;
    let Response::AzureSetupStart { id, .. } = begin(&w, "create").await else {
        panic!()
    };
    // A second while the first waits is refused.
    let r = begin(&w, "create").await;
    assert!(
        matches!(&r, Response::Error { message } if message.contains("already")),
        "{r:?}"
    );
    assert!(matches!(
        w.d.request(Request::AzureSetupCancel { id: id.clone() })
            .await,
        Response::Ok
    ));
    // Long past when the sign-in would have finished: nothing was made.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!made_any(&log));
    let r = w.d.request(Request::AzureSetupStatus { id }).await;
    assert!(
        matches!(&r, Response::AzureSetupState { state, .. } if state == "cancelled"),
        "{r:?}"
    );
    match w.d.request(Request::AzureAppList).await {
        Response::AzureApps { apps } => assert!(apps.is_empty()),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_fleet_with_its_app_is_not_set_up_again() {
    let (w, _) = world(Mode::default()).await;
    let Response::AzureSetupStart { id, .. } = begin(&w, "create").await else {
        panic!()
    };
    settled(&w, &id).await;
    let r = begin(&w, "create").await;
    assert!(
        matches!(&r, Response::Error { message } if message.contains("has its Entra app")),
        "{r:?}"
    );
}
