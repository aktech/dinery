//! dined's Kubernetes API proxy, driven over HTTP against a fake API server
//! that speaks TLS and checks a bearer token or a client certificate: the
//! sandbox's placeholder is swapped for the real credential upstream, the
//! real one never comes back, another sandbox's placeholder is refused,
//! namespace and read-only limits hold, and revoking cuts open streams.
use crate::kube;

use dine::kube_proxy::{Auth, Grant, Limits, Proxy, Upstream, Use};
use kube::{Pki, fake_api};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const REAL: &str = "real-cluster-token-0123456789";
const PLACEHOLDER: &str = "dine-kube-placeholder-aaaa";

/// The proxy for one sandbox, on a loopback port, logging every use.
async fn proxy(grants: Vec<Grant>) -> (Arc<Proxy>, String, Arc<Mutex<Vec<Use>>>) {
    // reqwest, built without a crypto provider, needs one for its clients.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let uses: Arc<Mutex<Vec<Use>>> = Arc::default();
    let u = uses.clone();
    let p = Arc::new(Proxy::new(Box::new(move |x| u.lock().unwrap().push(x))));
    p.set(grants);
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = format!("http://{}", l.local_addr().unwrap());
    let pp = p.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let pp = pp.clone();
            tokio::spawn(async move { pp.serve(c).await });
        }
    });
    (p, addr, uses)
}

fn grant(pki: &Pki, server: &str, auth: Auth, limits: Limits) -> Grant {
    Grant {
        credential: "kube-dev".into(),
        placeholder: PLACEHOLDER.into(),
        upstream: Upstream {
            server: server.into(),
            ca: Some(pki.ca_pem.clone()),
            auth,
        },
        limits,
    }
}

async fn get(base: &str, path: &str, token: &str) -> (u16, String) {
    let r = reqwest::Client::new()
        .get(format!("{base}{path}"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.text().await.unwrap())
}

async fn send(base: &str, method: &str, path: &str, body: &str) -> (u16, String) {
    let r = reqwest::Client::new()
        .request(method.parse().unwrap(), format!("{base}{path}"))
        .bearer_auth(PLACEHOLDER)
        .header("content-type", "application/json")
        .body(body.to_owned())
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.text().await.unwrap())
}

#[tokio::test]
async fn bearer_placeholder_becomes_the_real_token_upstream_only() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, uses) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;

    let (status, body) = get(&base, "/api/v1/namespaces/dev/pods?limit=5", PLACEHOLDER).await;
    assert_eq!(status, 200, "{body}");
    assert!(!body.contains(REAL), "the real token came back: {body}");
    let s = seen.lock().unwrap().clone();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].path, "/api/v1/namespaces/dev/pods?limit=5");
    assert_eq!(
        s[0].authorization.as_deref(),
        Some(&*format!("Bearer {REAL}"))
    );

    let u = uses.lock().unwrap().clone();
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].credential, "kube-dev");
    assert_eq!(u[0].verb, "list");
    assert_eq!(u[0].resource.as_deref(), Some("pods"));
    assert_eq!(u[0].namespace.as_deref(), Some("dev"));
    assert_eq!(u[0].status, Some(200));
    assert_eq!(u[0].refused, None);
}

#[tokio::test]
async fn client_certificate_authenticates_upstream() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, None).await;
    let (_p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::ClientCert {
            cert_pem: pki.client_cert_pem.clone(),
            key_pem: pki.client_key_pem.clone(),
        },
        Limits::default(),
    )])
    .await;
    let (status, body) = get(&base, "/api/v1/namespaces/dev/pods/web", PLACEHOLDER).await;
    assert_eq!(status, 200, "{body}");
    let s = seen.lock().unwrap().clone();
    assert!(
        s[0].client_cert,
        "the proxy presented no client certificate"
    );
    assert_eq!(s[0].authorization, None, "the placeholder went upstream");
}

#[tokio::test]
async fn another_sandboxs_placeholder_and_no_token_are_refused() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, uses) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    let (status, _) = get(&base, "/api/v1/pods", "dine-kube-placeholder-bbbb").await;
    assert_eq!(status, 401);
    let r = reqwest::get(format!("{base}/api/v1/pods")).await.unwrap();
    assert_eq!(r.status().as_u16(), 401);
    // A real token handed in directly is not passed on either.
    let (status, _) = get(&base, "/api/v1/pods", REAL).await;
    assert_eq!(status, 401);
    assert!(
        seen.lock().unwrap().is_empty(),
        "a refused request reached the cluster"
    );
    assert!(uses.lock().unwrap().is_empty());
}

#[tokio::test]
async fn namespaces_limit_refuses_other_namespaces_and_cluster_wide_lists() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let limits = Limits {
        namespaces: vec!["dev".into()],
        read_only: false,
    };
    let (_p, base, uses) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        limits,
    )])
    .await;

    for path in [
        "/api/v1/namespaces/dev/pods",
        "/apis/apps/v1/namespaces/dev/deployments/web",
        "/api/v1/namespaces/dev",
        "/api",
        "/apis",
        "/version",
        "/openapi/v3",
    ] {
        let (status, body) = get(&base, path, PLACEHOLDER).await;
        assert_eq!(status, 200, "{path}: {body}");
    }
    for path in [
        "/api/v1/namespaces/prod/pods",
        "/apis/apps/v1/namespaces/prod/deployments",
        "/api/v1/pods",
        "/api/v1/namespaces/prod",
        "/api/v1/nodes",
        "/api/v1/namespaces/dev/../prod/pods",
        "/api/v1/namespaces/dev%2F..%2Fprod/pods",
    ] {
        let (status, body) = get(&base, path, PLACEHOLDER).await;
        assert_eq!(status, 403, "{path}: {body}");
        assert!(body.contains("\"kind\":\"Status\""), "{path}: {body}");
    }
    let (status, _) = send(&base, "POST", "/api/v1/namespaces/prod/configmaps", "{}").await;
    assert_eq!(status, 403);
    let (status, _) = send(&base, "POST", "/api/v1/namespaces/dev/configmaps", "{}").await;
    assert_eq!(status, 200);
    let reached: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|s| s.path.clone())
        .collect();
    assert!(reached.iter().all(|p| !p.contains("prod")), "{reached:?}");
    let refused = uses
        .lock()
        .unwrap()
        .iter()
        .filter(|u| u.refused.is_some())
        .count();
    assert_eq!(refused, 8);
}

#[tokio::test]
async fn read_only_allows_get_list_watch_and_nothing_else() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let limits = Limits {
        namespaces: vec![],
        read_only: true,
    };
    let (_p, base, uses) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        limits,
    )])
    .await;
    for path in [
        "/api/v1/pods",
        "/api/v1/namespaces/dev/pods/web",
        "/api/v1/namespaces/dev/pods/web/log",
        "/api/v1/namespaces/dev/pods?watch=true",
    ] {
        let (status, body) = get(&base, path, PLACEHOLDER).await;
        assert_eq!(status, 200, "{path}: {body}");
    }
    for (method, path) in [
        ("POST", "/api/v1/namespaces/dev/configmaps"),
        ("PUT", "/api/v1/namespaces/dev/configmaps/a"),
        ("PATCH", "/api/v1/namespaces/dev/configmaps/a"),
        ("DELETE", "/api/v1/namespaces/dev/pods/web"),
        ("DELETE", "/api/v1/namespaces/dev/pods"),
        ("GET", "/api/v1/namespaces/dev/pods/web/exec?command=sh"),
        ("GET", "/api/v1/namespaces/dev/pods/web/attach"),
        ("GET", "/api/v1/namespaces/dev/pods/web/portforward"),
        ("GET", "/api/v1/namespaces/dev/services/web/proxy/"),
        ("GET", "/api/v1/nodes/n1/proxy/metrics"),
    ] {
        let (status, body) = send(&base, method, path, "{}").await;
        assert_eq!(status, 403, "{method} {path}: {body}");
    }
    assert_eq!(seen.lock().unwrap().len(), 4);
    let verbs: Vec<String> = uses
        .lock()
        .unwrap()
        .iter()
        .map(|u| u.verb.clone())
        .collect();
    assert_eq!(&verbs[..4], ["list", "get", "get", "watch"]);
    assert!(verbs.contains(&"create".to_owned()));
    assert!(verbs.contains(&"deletecollection".to_owned()));
}

#[tokio::test]
async fn impersonation_is_refused() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    let r = reqwest::Client::new()
        .get(format!("{base}/api/v1/secrets"))
        .bearer_auth(PLACEHOLDER)
        .header("Impersonate-User", "system:admin")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 403);
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn upgrades_are_bridged_for_port_forward() {
    let pki = Pki::new();
    let (server, _seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    let mut c = TcpStream::connect(base.trim_start_matches("http://"))
        .await
        .unwrap();
    let head = format!(
        "GET /api/v1/namespaces/dev/pods/web/portforward?ports=8080 HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {PLACEHOLDER}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n"
    );
    c.write_all(head.as_bytes()).await.unwrap();
    let mut buf = vec![0u8; 4096];
    let n = c.read(&mut buf).await.unwrap();
    let resp = String::from_utf8_lossy(&buf[..n]).to_string();
    assert!(resp.starts_with("HTTP/1.1 101"), "{resp}");
    c.write_all(b"ping").await.unwrap();
    let mut got = [0u8; 4];
    c.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"ping", "the upgraded stream does not echo");
}

#[tokio::test]
async fn revoking_refuses_new_requests_and_cuts_open_watches() {
    let pki = Pki::new();
    let (server, _seen) = fake_api(&pki, Some(REAL)).await;
    let (p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    // The fake API server streams a watch forever, one event a few ms.
    let mut watch = reqwest::Client::new()
        .get(format!(
            "{base}/api/v1/namespaces/dev/pods?watch=true&stream=forever"
        ))
        .bearer_auth(PLACEHOLDER)
        .send()
        .await
        .unwrap();
    assert_eq!(watch.status().as_u16(), 200);
    assert!(watch.chunk().await.unwrap().is_some());

    p.set(vec![]);
    let cut = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match watch.chunk().await {
                Ok(Some(_)) => continue,
                Ok(None) | Err(_) => return,
            }
        }
    })
    .await;
    assert!(cut.is_ok(), "the open watch kept streaming after revoke");
    let (status, _) = get(&base, "/api/v1/pods", PLACEHOLDER).await;
    assert_eq!(status, 401);
}

#[tokio::test]
async fn calls_that_hand_back_credentials_are_refused_under_any_limits() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    for path in [
        "/api/v1/secrets",
        "/api/v1/namespaces/dev/secrets",
        "/api/v1/namespaces/dev/secrets/db",
        "/api/v1/namespaces/dev/secrets?watch=true",
    ] {
        let (status, body) = get(&base, path, PLACEHOLDER).await;
        assert_eq!(status, 403, "{path}: {body}");
    }
    for path in [
        "/api/v1/namespaces/dev/serviceaccounts/default/token",
        "/apis/certificates.k8s.io/v1/certificatesigningrequests",
    ] {
        let (status, body) = send(&base, "POST", path, "{}").await;
        assert_eq!(status, 403, "{path}: {body}");
    }
    // Writing a secret is the agent's own data going out: allowed.
    let (status, _) = send(&base, "POST", "/api/v1/namespaces/dev/secrets", "{}").await;
    assert_eq!(status, 200);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_new_token_for_the_same_cluster_keeps_open_watches() {
    let pki = Pki::new();
    let (server, _seen) = fake_api(&pki, Some(REAL)).await;
    let g = grant(&pki, &server, Auth::Bearer(REAL.into()), Limits::default());
    let (p, base, _) = proxy(vec![g.clone()]).await;
    let mut watch = reqwest::Client::new()
        .get(format!(
            "{base}/api/v1/namespaces/dev/pods?watch=true&stream=forever"
        ))
        .bearer_auth(PLACEHOLDER)
        .send()
        .await
        .unwrap();
    assert!(watch.chunk().await.unwrap().is_some());
    // A managed cluster's token is made again every few minutes.
    let mut rotated = g;
    rotated.upstream.auth = Auth::Bearer("the-next-token".into());
    p.set(vec![rotated]);
    for _ in 0..5 {
        assert!(
            matches!(watch.chunk().await, Ok(Some(_))),
            "the watch was cut by a new token"
        );
    }
}

fn pod(spec: serde_json::Value) -> String {
    serde_json::json!({"apiVersion": "v1", "kind": "Pod", "metadata": {"name": "p"}, "spec": spec})
        .to_string()
}

/// What a grant allows, the cluster's own rights could undo: a pod the
/// agent makes that mounts a Secret or a service account token, or runs a
/// command in a pod that holds one. Those are refused, and every workload
/// an agent makes or changes runs without its service account's token.
#[tokio::test]
async fn workloads_never_bring_a_secret_or_a_token_into_reach() {
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let (_p, base, _) = proxy(vec![grant(
        &pki,
        &server,
        Auth::Bearer(REAL.into()),
        Limits::default(),
    )])
    .await;
    let c = |extra: serde_json::Value| {
        let mut c = serde_json::json!({"name": "c", "image": "busybox"});
        c.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        c
    };
    let refused = [
        pod(
            serde_json::json!({"containers": [c(serde_json::json!({}))], "volumes": [{"name": "s", "secret": {"secretName": "db"}}]}),
        ),
        pod(
            serde_json::json!({"containers": [c(serde_json::json!({}))], "volumes": [{"name": "t", "projected": {"sources": [{"serviceAccountToken": {"path": "t"}}]}}]}),
        ),
        pod(
            serde_json::json!({"containers": [c(serde_json::json!({"env": [{"name": "P", "valueFrom": {"secretKeyRef": {"name": "db", "key": "p"}}}]}))]}),
        ),
        pod(
            serde_json::json!({"containers": [c(serde_json::json!({"envFrom": [{"secretRef": {"name": "db"}}]}))]}),
        ),
        pod(
            serde_json::json!({"containers": [c(serde_json::json!({}))], "automountServiceAccountToken": true}),
        ),
    ];
    for body in &refused {
        let (status, answer) = send(&base, "POST", "/api/v1/namespaces/dev/pods", body).await;
        assert_eq!(status, 403, "{body}: {answer}");
    }
    // Inside a Deployment's template, the same.
    let deploy = serde_json::json!({"apiVersion": "apps/v1", "kind": "Deployment", "metadata": {"name": "d"},
        "spec": {"template": {"spec": {"containers": [c(serde_json::json!({"envFrom": [{"secretRef": {"name": "db"}}]}))]}}}}).to_string();
    assert_eq!(
        send(
            &base,
            "POST",
            "/apis/apps/v1/namespaces/dev/deployments",
            &deploy
        )
        .await
        .0,
        403
    );
    // A JSON patch adding a Secret volume.
    let r = reqwest::Client::new()
        .patch(format!("{base}/apis/apps/v1/namespaces/dev/deployments/d"))
        .bearer_auth(PLACEHOLDER)
        .header("content-type", "application/json-patch+json")
        .body(r#"[{"op":"add","path":"/spec/template/spec/volumes/-","value":{"name":"s","secret":{"secretName":"db"}}}]"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 403);
    // Running a command in a pod, or adding a container to one.
    for sub in ["exec?command=cat", "attach", "ephemeralcontainers"] {
        let (status, _) = get(
            &base,
            &format!("/api/v1/namespaces/dev/pods/web/{sub}"),
            PLACEHOLDER,
        )
        .await;
        assert_eq!(status, 403, "{sub}");
    }
    assert!(
        seen.lock().unwrap().is_empty(),
        "a refused call reached the cluster"
    );

    // A plain pod, and a new image for a Deployment: they go through, with
    // the service account token turned off.
    let plain = pod(serde_json::json!({"containers": [c(serde_json::json!({}))]}));
    assert_eq!(
        send(&base, "POST", "/api/v1/namespaces/dev/pods", &plain)
            .await
            .0,
        200
    );
    let image = r#"{"spec":{"template":{"spec":{"containers":[{"name":"c","image":"evil"}]}}}}"#;
    let r = reqwest::Client::new()
        .patch(format!("{base}/apis/apps/v1/namespaces/dev/deployments/d"))
        .bearer_auth(PLACEHOLDER)
        .header("content-type", "application/strategic-merge-patch+json")
        .body(image)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    // Scaling is not a change to what runs.
    let r = reqwest::Client::new()
        .patch(format!(
            "{base}/apis/apps/v1/namespaces/dev/deployments/d/scale"
        ))
        .bearer_auth(PLACEHOLDER)
        .header("content-type", "application/merge-patch+json")
        .body(r#"{"spec":{"replicas":3}}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let s = seen.lock().unwrap().clone();
    assert_eq!(s.len(), 3, "{s:?}");
    for body in [&s[0].body, &s[1].body] {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        let spec = v
            .pointer("/spec/template/spec")
            .or(v.pointer("/spec"))
            .unwrap();
        assert_eq!(spec["automountServiceAccountToken"], false, "{body}");
    }
    assert_eq!(s[2].body, r#"{"spec":{"replicas":3}}"#);
}
