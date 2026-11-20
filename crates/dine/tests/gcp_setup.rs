//! Connect Google Cloud's setup with the owner's one-time token, against a
//! fake Google at the HTTP boundary: what is made, in which order, bound
//! to what, and what a failure halfway leaves listed.

use dine::gcp::Endpoints;
use dine::gcp_setup::{Google, Made, Plan, add_bindings, role_problem};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;

const TOKEN: &str = "ya29.owners-one-time-token";

#[derive(Default)]
struct Fake {
    /// Every call: method, path with query, token, billed project, body.
    calls: Vec<(String, String, String, String, Value)>,
    /// The project's IAM policy.
    policy: Value,
    /// Paths that answer 403 this many times... forever when u32::MAX.
    deny: Vec<String>,
    /// setIamPolicy on the new service account answers 404 this many times first.
    sa_not_yet: u32,
    /// The project policy's setIamPolicy answers 409 this many times first.
    etag_races: u32,
    /// Extra permissions a role holds: (role, permission).
    extra: Vec<(String, String)>,
    /// The project's Resource Manager API is off: billed reads of the project fail.
    crm_off: bool,
}

async fn google(fake: Fake) -> (Endpoints, Arc<Mutex<Fake>>) {
    let fake = Arc::new(Mutex::new(fake));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let f = fake.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let f = f.clone();
            let svc =
                hyper::service::service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                    let f = f.clone();
                    async move {
                        let method = req.method().to_string();

                        let path = req.uri().path_and_query().unwrap().to_string();
                        let h = |k: &str| {
                            req.headers()
                                .get(k)
                                .map(|v| v.to_str().unwrap().to_owned())
                                .unwrap_or_default()
                        };
                        let (auth, billed) = (h("authorization"), h("x-goog-user-project"));
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                        let (code, answer) = answer(
                            &mut f.lock().unwrap(),
                            &method,
                            &path,
                            &auth,
                            &billed,
                            v,
                            &body,
                        );
                        Ok::<_, std::convert::Infallible>(
                            hyper::Response::builder()
                                .status(code)
                                .header("content-type", "application/json")
                                .body(Full::new(Bytes::from(answer.to_string())))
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
    let e = Endpoints {
        sts: format!("{base}/v1/token"),
        iam_credentials: base.clone(),
        iam: base.clone(),
        resource_manager: base.clone(),
        service_usage: base.clone(),
        revoke: format!("{base}/revoke"),
        oauth_token: format!("{base}/token"),
    };
    (e, fake)
}

fn answer(
    f: &mut Fake,
    method: &str,
    path: &str,
    auth: &str,
    billed: &str,
    v: Value,
    raw: &[u8],
) -> (u16, Value) {
    // This machine's own port watcher looks at every new port's root.
    if path == "/" {
        return (404, json!({}));
    }
    f.calls.push((
        method.into(),
        path.into(),
        auth.into(),
        billed.into(),
        v.clone(),
    ));
    if path == "/revoke" {
        let form: std::collections::HashMap<String, String> =
            form_urlencoded::parse(raw).into_owned().collect();
        return match form.get("token").map(String::as_str) {
            Some(TOKEN) => (200, json!({})),
            _ => (400, json!({"error": "invalid_token"})),
        };
    }
    if auth != format!("Bearer {TOKEN}") {
        return (
            401,
            json!({"error": {"status": "UNAUTHENTICATED", "message": "no token"}}),
        );
    }
    if f.deny.iter().any(|d| path.contains(d.as_str())) {
        return (
            403,
            json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "The caller does not have permission"}}),
        );
    }
    let p = path.split('?').next().unwrap();
    if method == "GET"
        && (p.starts_with("/v1/roles/") || p.starts_with("/v1/projects/demo-project/roles/"))
    {
        let role = p.trim_start_matches("/v1/");
        let mut perms = vec![json!("resourcemanager.projects.get")];
        perms.extend(
            f.extra
                .iter()
                .filter(|(r, _)| r == role)
                .map(|(_, x)| json!(x)),
        );
        return (200, json!({"name": role, "includedPermissions": perms}));
    }
    match (method, p) {
        ("GET", "/v1/projects/demo-project") if f.crm_off && billed == "demo-project" => (
            403,
            json!({"error": {"code": 403, "status": "PERMISSION_DENIED", "message": "Cloud Resource Manager API has not been used in project 123456789012 before or it is disabled. SERVICE_DISABLED"}}),
        ),
        ("GET", "/v1/projects/demo-project") => (
            200,
            json!({"projectId": "demo-project", "projectNumber": "123456789012", "lifecycleState": "ACTIVE"}),
        ),
        ("POST", "/v1/projects/123456789012/services:batchEnable") => (
            200,
            json!({"name": "operations/acf.enable-1", "done": false}),
        ),
        ("GET", "/v1/operations/acf.enable-1") => (
            200,
            json!({"name": "operations/acf.enable-1", "done": true}),
        ),
        ("POST", "/v1/projects/demo-project/locations/global/workloadIdentityPools") => (
            200,
            json!({"name": "projects/demo-project/locations/global/workloadIdentityPools/dine-a1b2c3/operations/op-pool", "done": true}),
        ),
        (
            "POST",
            "/v1/projects/demo-project/locations/global/workloadIdentityPools/dine-a1b2c3/providers",
        ) => (
            200,
            json!({"name": "projects/demo-project/locations/global/workloadIdentityPools/dine-a1b2c3/providers/dine/operations/op-prov", "done": true}),
        ),
        ("POST", "/v1/projects/demo-project/roles") => (
            200,
            json!({"name": format!("projects/demo-project/roles/{}", v["roleId"].as_str().unwrap_or_default())}),
        ),
        ("POST", "/v1/projects/demo-project/serviceAccounts") => {
            let id = v["accountId"].as_str().unwrap_or_default();
            (
                200,
                json!({"email": format!("{id}@demo-project.iam.gserviceaccount.com")}),
            )
        }
        (
            "POST",
            "/v1/projects/demo-project/serviceAccounts/dine-a1b2c3@demo-project.iam.gserviceaccount.com:setIamPolicy",
        ) => {
            if f.sa_not_yet > 0 {
                f.sa_not_yet -= 1;
                return (
                    404,
                    json!({"error": {"status": "NOT_FOUND", "message": "not yet"}}),
                );
            }
            (200, v["policy"].clone())
        }
        ("POST", "/v1/projects/demo-project:getIamPolicy") => (200, f.policy.clone()),
        ("POST", "/v1/projects/demo-project:setIamPolicy") => {
            if f.etag_races > 0 {
                f.etag_races -= 1;
                return (
                    409,
                    json!({"error": {"status": "ABORTED", "message": "There were concurrent policy changes"}}),
                );
            }
            f.policy = v["policy"].clone();
            (200, f.policy.clone())
        }
        (
            "POST",
            "/v1/projects/demo-project/serviceAccounts/dine-a1b2c3-run@demo-project.iam.gserviceaccount.com:setIamPolicy",
        ) => (200, v["policy"].clone()),
        _ => (
            404,
            json!({"error": {"status": "NOT_FOUND", "message": format!("no {method} {path}")}}),
        ),
    }
}

fn http() -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    dine::push::http_client().unwrap()
}

fn plan(preset: &str) -> Plan {
    Plan::new("demo-project", Some(preset), &[], "a1b2c3").unwrap()
}

async fn run(e: &Endpoints, plan: &Plan) -> (Result<Made, (Made, String)>, Vec<Made>) {
    let heard: Arc<Mutex<Vec<Made>>> = Arc::default();
    let h = heard.clone();
    let http = http();
    let g = Google {
        http: &http,
        e,
        token: TOKEN,
        project_id: &plan.project_id,
        patience: Duration::from_secs(5),
    };
    let jwks = json!({"keys": [{"kty": "EC", "kid": "k1"}]});
    let (made, r) = dine::gcp_setup::run(&g, plan, &jwks, &move |m: &Made| {
        h.lock().unwrap().push(m.clone())
    })
    .await;
    let heard = heard.lock().unwrap().clone();
    (r.map(|()| made.clone()).map_err(|why| (made, why)), heard)
}

#[tokio::test]
async fn setup_makes_a_pool_that_trusts_only_dines_key_and_this_connections_subject() {
    let existing = json!({"version": 1, "etag": "BwE", "bindings": [{"role": "roles/viewer", "members": ["user:alice@example.com"]}]});
    let (e, fake) = google(Fake {
        policy: existing,
        sa_not_yet: 2,
        etag_races: 1,
        ..Default::default()
    })
    .await;
    let (r, heard) = run(&e, &plan("read-only")).await;
    let made = r.expect("set up");
    let f = made.federation.clone().unwrap();
    assert_eq!(f.project_number, "123456789012");
    assert_eq!(f.pool, "dine-a1b2c3");
    assert_eq!(f.subject, "dine:a1b2c3");
    assert_eq!(f.roles, ["roles/viewer"]);
    assert_eq!(f.act_as, None);
    let cleanup = dine::gcp_setup::cleanup_commands("demo-project", &f, &plan("read-only").email());
    assert_eq!(
        cleanup,
        [
            "gcloud projects remove-iam-policy-binding demo-project --member=serviceAccount:dine-a1b2c3@demo-project.iam.gserviceaccount.com --role=roles/viewer",
            "gcloud iam service-accounts delete dine-a1b2c3@demo-project.iam.gserviceaccount.com --project=demo-project",
            "gcloud iam workload-identity-pools delete dine-a1b2c3 --location=global --project=demo-project",
        ]
    );
    assert_eq!(heard.last().unwrap().steps, made.steps);
    assert!(made.steps.len() >= 5, "{:?}", made.steps);

    let fake = fake.lock().unwrap();
    // Every call carries the owner's token and bills the target project.
    for (_, path, auth, billed, _) in &fake.calls {
        assert_eq!(auth, &format!("Bearer {TOKEN}"), "{path}");
        assert_eq!(billed, "demo-project", "{path}");
    }
    let body = |p: &str| {
        fake.calls
            .iter()
            .find(|c| c.1.starts_with(p))
            .unwrap_or_else(|| panic!("no call to {p}"))
            .4
            .clone()
    };
    let enabled = body("/v1/projects/123456789012/services:batchEnable");
    assert_eq!(
        enabled["serviceIds"],
        json!([
            "iam.googleapis.com",
            "iamcredentials.googleapis.com",
            "sts.googleapis.com",
            "cloudresourcemanager.googleapis.com"
        ])
    );
    let provider = body(
        "/v1/projects/demo-project/locations/global/workloadIdentityPools/dine-a1b2c3/providers?workloadIdentityPoolProviderId=dine",
    );
    assert_eq!(
        provider["oidc"]["issuerUri"],
        "https://dine.invalid/gcp/a1b2c3"
    );
    let jwks: Value = serde_json::from_str(provider["oidc"]["jwksJson"].as_str().unwrap()).unwrap();
    assert_eq!(jwks["keys"][0]["kid"], "k1");
    assert_eq!(
        provider["attributeMapping"],
        json!({"google.subject": "assertion.sub"})
    );
    assert_eq!(
        provider["attributeCondition"],
        "assertion.sub == 'dine:a1b2c3'"
    );
    // Only this connection's subject may act as the service account.
    let sa = body(
        "/v1/projects/demo-project/serviceAccounts/dine-a1b2c3@demo-project.iam.gserviceaccount.com:setIamPolicy",
    );
    assert_eq!(
        sa["policy"]["bindings"],
        json!([{"role": "roles/iam.workloadIdentityUser", "members": [f.principal()]}])
    );
    // The roles go to the service account; the owner's binding stays.
    let b = &fake.policy["bindings"];
    assert_eq!(
        b,
        &json!([{"role": "roles/viewer", "members": ["user:alice@example.com", "serviceAccount:dine-a1b2c3@demo-project.iam.gserviceaccount.com"]}])
    );
    assert_eq!(fake.policy["etag"], "BwE");
    assert_eq!(fake.policy["version"], 3);
    // Read-only never touches the runtime service account.
    assert!(!fake.calls.iter().any(|c| c.1.contains("-compute@")));
}

#[tokio::test]
async fn cloud_run_deploys_as_a_runtime_service_account_of_its_own_with_no_roles() {
    let (e, fake) = google(Fake {
        policy: json!({"etag": "BwE", "bindings": [{"role": "roles/owner", "members": ["user:alice@example.com"]}]}),
        ..Default::default()
    })
    .await;
    let (r, _) = run(&e, &plan("cloud-run")).await;
    let f = r.expect("set up").federation.unwrap();
    let runtime = "dine-a1b2c3-run@demo-project.iam.gserviceaccount.com";
    assert_eq!(f.act_as.as_deref(), Some(runtime));
    let cleanup = dine::gcp_setup::cleanup_commands("demo-project", &f, &plan("cloud-run").email());
    assert!(
        cleanup.contains(&format!(
            "gcloud iam service-accounts delete {runtime} --project=demo-project"
        )),
        "{cleanup:?}"
    );
    let fake = fake.lock().unwrap();
    let roles: Vec<&str> = fake.policy["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["role"].as_str().unwrap())
        .collect();
    assert_eq!(
        roles,
        [
            "roles/owner",
            "roles/artifactregistry.writer",
            "projects/demo-project/roles/dineRunDeployer_a1b2c3"
        ]
    );
    // dine's own role holds only deploy permissions: no job runs with other commands.
    let made_role = fake
        .calls
        .iter()
        .find(|c| c.0 == "POST" && c.1 == "/v1/projects/demo-project/roles")
        .expect("dine's Cloud Run role was made");
    assert_eq!(made_role.4["roleId"], "dineRunDeployer_a1b2c3");
    let perms: Vec<&str> = made_role.4["role"]["includedPermissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(perms.contains(&"run.services.create"));
    assert!(
        !perms
            .iter()
            .any(|p| dine::gcp_setup::escalates(p) || p.starts_with("run.jobs.")),
        "{perms:?}"
    );
    assert!(
        cleanup.contains(
            &"gcloud iam roles delete dineRunDeployer_a1b2c3 --project=demo-project".to_owned()
        ),
        "{cleanup:?}"
    );
    // The runtime account is made with no roles, and only dine's service account may act as it.
    assert!(
        fake.calls
            .iter()
            .any(|c| c.1 == "/v1/projects/demo-project/serviceAccounts"
                && c.4["accountId"] == "dine-a1b2c3-run")
    );
    let set = fake
        .calls
        .iter()
        .find(|c| {
            c.1 == format!("/v1/projects/demo-project/serviceAccounts/{runtime}:setIamPolicy")
        })
        .expect("act-as granted on the runtime service account");
    assert_eq!(
        set.4["policy"]["bindings"],
        json!([{"role": "roles/iam.serviceAccountUser", "members": ["serviceAccount:dine-a1b2c3@demo-project.iam.gserviceaccount.com"]}])
    );
    // The project's default compute account, often an Editor, is never touched.
    assert!(!fake.calls.iter().any(|c| c.1.contains("-compute@")));
    assert!(
        !fake.policy.to_string().contains(runtime),
        "the runtime account holds no project role"
    );
}

#[tokio::test]
async fn a_role_that_could_escalate_is_refused_before_anything_is_made() {
    for perm in [
        "resourcemanager.projects.setIamPolicy",
        "iam.serviceAccounts.actAs",
        "iam.serviceAccounts.getAccessToken",
        "compute.instances.setMetadata",
        "cloudbuild.builds.create",
        "storage.buckets.setIamPolicy",
    ] {
        let (e, fake) = google(Fake {
            extra: vec![("projects/demo-project/roles/deployer".into(), perm.into())],
            ..Default::default()
        })
        .await;
        let plan = Plan::new(
            "demo-project",
            None,
            &["projects/demo-project/roles/deployer".into()],
            "a1b2c3",
        )
        .unwrap();
        let (r, _) = run(&e, &plan).await;
        let (made, why) = r.expect_err(perm);
        assert!(
            why.contains(perm) && why.contains("nothing else was made"),
            "{why}"
        );
        assert!(made.federation.is_none());
        let fake = fake.lock().unwrap();
        assert!(
            fake.calls
                .iter()
                .all(|c| c.0 == "GET" || c.1.ends_with("services:batchEnable")),
            "only reads and enabling APIs before the refusal: {:?}",
            fake.calls.iter().map(|c| &c.1).collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn a_policy_answer_without_etag_or_bindings_is_never_written_back() {
    let (e, fake) = google(Fake {
        policy: json!({}),
        ..Default::default()
    })
    .await;
    let (r, _) = run(&e, &plan("read-only")).await;
    let (_, why) = r.expect_err("refused");
    assert!(why.contains("no etag or bindings"), "{why}");
    assert!(
        !fake
            .lock()
            .unwrap()
            .calls
            .iter()
            .any(|c| c.1 == "/v1/projects/demo-project:setIamPolicy")
    );
}

#[tokio::test]
async fn a_failure_halfway_says_why_and_lists_what_was_made() {
    let (e, _) = google(Fake {
        deny: vec!["/serviceAccounts".into()],
        ..Default::default()
    })
    .await;
    let (r, _) = run(&e, &plan("read-only")).await;
    let (made, why) = r.expect_err("the service account was refused");
    assert!(why.contains("PERMISSION_DENIED"), "{why}");
    assert!(!why.contains(TOKEN));
    assert!(
        made.steps.iter().any(|s| s.contains("pool dine-a1b2c3")),
        "{:?}",
        made.steps
    );
    assert!(made.federation.is_some());
}

#[tokio::test]
async fn the_one_time_token_is_revoked() {
    let (e, fake) = google(Fake::default()).await;
    assert!(dine::gcp_setup::revoke(&http(), &e, TOKEN).await);
    assert!(fake.lock().unwrap().calls.iter().any(|c| c.1 == "/revoke"));
}

#[test]
fn roles_that_would_let_agents_escalate_are_refused() {
    for r in [
        "roles/owner",
        "roles/editor",
        "roles/iam.serviceAccountTokenCreator",
        "roles/resourcemanager.projectIamAdmin",
        "roles/iam.serviceAccountUser",
    ] {
        assert!(role_problem(r).is_some(), "{r}");
    }
    for r in [
        "roles/viewer",
        "roles/run.developer",
        "projects/demo-project/roles/deployer",
    ] {
        assert_eq!(role_problem(r), None, "{r}");
    }
    for r in [
        "viewer",
        "roles/",
        "roles/a b",
        "roles/../owner",
        "projects/X/roles/y",
    ] {
        assert!(role_problem(r).is_some(), "{r}");
    }
    assert!(Plan::new("demo-project", None, &[], "a1b2c3").is_err());
    // A custom role of another project is never granted here.
    let other = Plan::new(
        "demo-project",
        None,
        &["projects/other-project/roles/x".into()],
        "a1b2c3",
    );
    assert!(other.unwrap_err().contains("another project"));
    for p in [
        "run.jobs.runWithOverrides",
        "container.pods.exec",
        "run.services.setIamPolicy",
        "iam.serviceAccounts.signJwt",
        "secretmanager.versions.access",
    ] {
        assert!(dine::gcp_setup::escalates(p), "{p}");
    }
    for p in [
        "run.services.create",
        "storage.objects.get",
        "resourcemanager.projects.getIamPolicy",
    ] {
        assert!(!dine::gcp_setup::escalates(p), "{p}");
    }
    assert!(Plan::new("Demo", Some("read-only"), &[], "a1b2c3").is_err());
    assert!(
        Plan::new(
            "demo-project",
            Some("read-only"),
            &["roles/owner".into()],
            "a1b2c3"
        )
        .is_err()
    );
    let p = Plan::new(
        "demo-project",
        Some("read-only"),
        &["roles/logging.viewer".into()],
        "a1b2c3",
    )
    .unwrap();
    assert_eq!(p.roles, ["roles/viewer", "roles/logging.viewer"]);
}

#[test]
fn bindings_are_added_without_touching_conditional_ones() {
    let mut p = json!({"bindings": [{"role": "roles/viewer", "members": ["user:bob@example.com"], "condition": {"expression": "true", "title": "t"}}]});
    add_bindings(
        &mut p,
        &["roles/viewer".into()],
        "serviceAccount:x@demo-project.iam.gserviceaccount.com",
    );
    let b = p["bindings"].as_array().unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b[0]["members"], json!(["user:bob@example.com"]));
    assert_eq!(
        b[1]["members"],
        json!(["serviceAccount:x@demo-project.iam.gserviceaccount.com"])
    );
}

#[tokio::test]
async fn a_project_whose_resource_manager_is_off_is_read_billed_to_the_client_project() {
    let (e, fake) = google(Fake {
        crm_off: true,
        policy: json!({"etag": "BwE", "bindings": [{"role": "roles/owner", "members": ["user:alice@example.com"]}]}),
        ..Default::default()
    })
    .await;
    let (r, _) = run(&e, &plan("read-only")).await;
    r.expect("set up");
    let fake = fake.lock().unwrap();
    let reads: Vec<&String> = fake
        .calls
        .iter()
        .filter(|c| c.1 == "/v1/projects/demo-project")
        .map(|c| &c.3)
        .collect();
    assert_eq!(
        reads,
        ["demo-project", ""],
        "billed to the project, then to the client's own"
    );
    // Resource Manager is enabled with the rest before the policy is read.
    let enable = fake
        .calls
        .iter()
        .position(|c| c.1.ends_with("services:batchEnable"))
        .unwrap();
    let policy = fake
        .calls
        .iter()
        .position(|c| c.1 == "/v1/projects/demo-project:getIamPolicy")
        .unwrap();
    assert!(enable < policy);
}
