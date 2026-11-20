//! A cluster granted to a sandbox, through a real dined, the stand-in msb
//! and the real `dine-guest services`: the sandbox gets a kubeconfig that
//! points at 127.0.0.1:7480 with a placeholder token of its own; requests
//! there reach the cluster with the real token, inside the cluster's
//! limits, each one in the sandbox's audit log; another sandbox's
//! placeholder is refused; revoking the cluster cuts it off.

use crate::common;
use crate::kube;
use common::fake::World;
use common::guest_bin;
use dine_proto::{PolicyChange, Request, Response, WorkspaceId};
use kube::{Pki, fake_api};
use std::path::Path;
use std::time::Duration;

const REAL: &str = "kube-real-token-77f1c0de9a";

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The guest's 7480, for the next sandbox the stand-in msb starts.
fn next_port(msb: &Path) -> u16 {
    let p = free_port();
    std::fs::write(msb.join("port-7480"), p.to_string()).unwrap();
    p
}

fn kubeconfig_of(w: &World, ws: &WorkspaceId) -> String {
    let f = w
        .msb
        .join("vms")
        .join(ws.sandbox_name())
        .join("fs/home/dine/.kube/config");
    std::fs::read_to_string(&f).unwrap_or_default()
}

fn token_in(kubeconfig: &str) -> String {
    let v: serde_json::Value = serde_json::from_str(kubeconfig).unwrap();
    v["users"][0]["user"]["token"].as_str().unwrap().to_owned()
}

/// A client trusting what the sandbox's kubeconfig `config` says.
fn client(config: &str) -> reqwest::Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let v: serde_json::Value = serde_json::from_str(config).unwrap();
    let ca = v["clusters"][0]["cluster"]["certificate-authority-data"]
        .as_str()
        .unwrap();
    let ca = data_encoding::BASE64.decode(ca.as_bytes()).unwrap();
    reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(&ca).unwrap()])
        .build()
        .unwrap()
}

async fn get(config: &str, port: u16, path: &str, token: &str) -> u16 {
    // The guest side may still be starting: dined holds it open in a loop.
    let mut last = None;
    for _ in 0..100 {
        let r = client(config)
            .get(format!("https://127.0.0.1:{port}{path}"))
            .bearer_auth(token)
            .send()
            .await;
        match r {
            Ok(r) => return r.status().as_u16(),
            Err(e) => last = Some(format!("{e:?}")),
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("nothing answers on the guest's 7480 (port {port}): {last:?}");
}

/// With DINE_TEST_KUBECTL set to a kubectl binary, kubectl itself reads
/// the sandbox's kubeconfig and goes through the proxy. Its requests are
/// read back from the cluster, then forgotten, so the test counts the same.
fn kubectl_through(kubeconfig: &str, port: u16) {
    let Some(kubectl) = std::env::var_os("DINE_TEST_KUBECTL") else {
        return;
    };
    let f = std::env::temp_dir().join(format!("dine-kubectl-{}", std::process::id()));
    std::fs::write(&f, kubeconfig.replace(":7480", &format!(":{port}"))).unwrap();
    let run = |path: &str| {
        std::process::Command::new(&kubectl)
            .arg("--kubeconfig")
            .arg(&f)
            .args(["get", "--raw", path])
            .output()
            .unwrap()
    };
    let ok = run("/api/v1/namespaces/dev/pods");
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(String::from_utf8_lossy(&ok.stdout).contains("/api/v1/namespaces/dev/pods"));
    let no = run("/api/v1/namespaces/prod/pods");
    assert!(!no.status.success());
    let err = String::from_utf8_lossy(&no.stderr);
    assert!(
        err.contains("namespace prod is not one this agent may use"),
        "{err}"
    );
    let _ = std::fs::remove_file(&f);
}

async fn audit(w: &World, ws: &WorkspaceId) -> Vec<dine_proto::audit::Entry> {
    match w
        .d
        .request(Request::SandboxAudit {
            workspace: ws.clone(),
        })
        .await
    {
        Response::Audit { entries } => entries,
        other => panic!("{other:?}"),
    }
}

// kubectl runs while the fake cluster answers on the same runtime.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_granted_cluster_works_through_the_sandboxs_own_kubeconfig_until_revoked() {
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    let pki = Pki::new();
    let (server, seen) = fake_api(&pki, Some(REAL)).await;
    let cfg = w.d.home.join("kubeconfig");
    std::fs::write(
        &cfg,
        serde_json::json!({
            "current-context": "dev",
            "clusters": [{"name": "c", "cluster": {
                "server": server,
                "certificate-authority-data": data_encoding::BASE64.encode(pki.ca_pem.as_bytes()),
            }}],
            "users": [{"name": "u", "user": {"token": REAL}}],
            "contexts": [{"name": "dev", "context": {"cluster": "c", "user": "u", "namespace": "dev"}}],
        })
        .to_string(),
    )
    .unwrap();
    let out = w.d.cli(&[
        "kube",
        "add",
        "--kubeconfig",
        &cfg.display().to_string(),
        "--namespace",
        "dev",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let port_a = next_port(&w.msb);
    let a = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "kube-dev",
        "hi",
    ]);
    w.wait_running(&a).await;
    let config_a = kubeconfig_of(&w, &a.workspace);
    assert!(!config_a.contains(REAL), "the real token is in the sandbox");
    let v: serde_json::Value = serde_json::from_str(&config_a).unwrap();
    assert_eq!(
        v["clusters"][0]["cluster"]["server"],
        "https://127.0.0.1:7480"
    );
    assert_eq!(v["contexts"][0]["context"]["namespace"], "dev");
    let token_a = token_in(&config_a);

    assert_eq!(
        get(&config_a, port_a, "/api/v1/namespaces/dev/pods", &token_a).await,
        200
    );
    assert_eq!(
        get(&config_a, port_a, "/api/v1/namespaces/prod/pods", &token_a).await,
        403
    );
    if std::env::var_os("DINE_TEST_KUBECTL").is_some() {
        kubectl_through(&config_a, port_a);
        seen.lock().unwrap().truncate(1);
    }
    let s = seen.lock().unwrap().clone();
    assert_eq!(s.len(), 1);
    assert_eq!(
        s[0].authorization.as_deref(),
        Some(&*format!("Bearer {REAL}"))
    );

    let log = audit(&w, &a.workspace).await;
    // kubectl's own two requests, when it ran, come after these two.
    let kubectl = if std::env::var_os("DINE_TEST_KUBECTL").is_some() {
        2
    } else {
        0
    };
    assert_eq!(log.len(), 2 + kubectl, "{log:?}");
    assert_eq!(log[0].service, "kubernetes");
    assert_eq!(log[0].credential, "kube-dev");
    assert_eq!(log[0].action, "list");
    assert_eq!(log[0].resource, "pods in dev");
    assert_eq!(log[0].status, Some(200));
    assert!(log[1].refused.as_deref().unwrap().contains("prod"));
    let cli = w.d.cli(&["audit", a.workspace.as_str()]);
    let printed = String::from_utf8_lossy(&cli.stdout);
    assert!(
        printed.contains("kubernetes kube-dev list pods in dev 200"),
        "{printed}"
    );
    assert!(printed.contains("refused: namespace prod"), "{printed}");

    // Another sandbox with the same cluster has a placeholder of its own,
    // which this sandbox's proxy refuses.
    let port_b = next_port(&w.msb);
    let b = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "kube-dev",
        "hi",
    ]);
    w.wait_running(&b).await;
    let token_b = token_in(&kubeconfig_of(&w, &b.workspace));
    assert_ne!(token_a, token_b);
    assert_eq!(
        get(&config_a, port_b, "/api/v1/namespaces/dev/pods", &token_b).await,
        200
    );
    assert_eq!(
        get(&config_a, port_a, "/api/v1/namespaces/dev/pods", &token_b).await,
        401
    );

    // Revoked: the sandbox restarts without it and its token works no more.
    let r =
        w.d.request(Request::UpdatePolicy {
            workspace: a.workspace.clone(),
            change: PolicyChange::Revoke {
                credential: "kube-dev".into(),
            },
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let gone = reqwest::Client::new()
            .get(format!(
                "http://127.0.0.1:{port_a}/api/v1/namespaces/dev/pods"
            ))
            .bearer_auth(&token_a)
            .send()
            .await
            .map(|r| r.status().as_u16() == 401)
            .unwrap_or(true);
        if gone && !kubeconfig_of(&w, &a.workspace).contains(&token_a) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "still granted after revoke"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A cluster `kube-dev` on a fake API in world `w`; the guest's 7480.
async fn granted_cluster(w: &World) -> (u16, String, String) {
    let pki = Pki::new();
    let (server, _seen) = fake_api(&pki, Some(REAL)).await;
    let cfg = w.d.home.join("kubeconfig");
    std::fs::write(
        &cfg,
        serde_json::json!({
            "current-context": "dev",
            "clusters": [{"name": "c", "cluster": {
                "server": server,
                "certificate-authority-data": data_encoding::BASE64.encode(pki.ca_pem.as_bytes()),
            }}],
            "users": [{"name": "u", "user": {"token": REAL}}],
            "contexts": [{"name": "dev", "context": {"cluster": "c", "user": "u", "namespace": "dev"}}],
        })
        .to_string(),
    )
    .unwrap();
    let out = w.d.cli(&[
        "kube",
        "add",
        "--kubeconfig",
        &cfg.display().to_string(),
        "--namespace",
        "dev",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let port = next_port(&w.msb);
    let a = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "kube-dev",
        "hi",
    ]);
    w.wait_running(&a).await;
    let config = kubeconfig_of(w, &a.workspace);
    let token = token_in(&config);
    assert_eq!(
        get(&config, port, "/api/v1/namespaces/dev/pods", &token).await,
        200
    );
    // The real (stand-in) servers keep running while dined restarts.
    std::mem::forget(pki);
    (port, config, token)
}

/// Calls the cluster in a loop, each call once (no retry), until `stop`;
/// what each failed call got.
fn call_in_a_loop(
    port: u16,
    config: String,
    token: String,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> tokio::task::JoinHandle<(usize, Vec<String>)> {
    tokio::spawn(async move {
        let c = client(&config);
        let (mut ok, mut failed) = (0, Vec::new());
        while !stop.load(std::sync::atomic::Ordering::SeqCst) {
            let r = c
                .get(format!(
                    "https://127.0.0.1:{port}/api/v1/namespaces/dev/pods"
                ))
                .bearer_auth(&token)
                .timeout(Duration::from_secs(40))
                .send()
                .await;
            match r {
                Ok(r) if r.status() == 200 => ok += 1,
                Ok(r) => failed.push(format!(
                    "{}: {}",
                    r.status(),
                    r.text().await.unwrap_or_default()
                )),
                Err(e) => failed.push(format!("{e:?}")),
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        (ok, failed)
    })
}

// Each deploy restarts dined. A sandbox calling its cluster all the while
// never sees a call fail: the port stays open and calls wait for the next
// dined.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandboxs_cluster_calls_never_fail_while_dined_restarts() {
    let mut w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    let (port, config, token) = granted_cluster(&w).await;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let calls = call_in_a_loop(port, config, token, stop.clone());
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        tokio::task::block_in_place(|| w.d.restart());
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let (ok, failed) = calls.await.unwrap();
    assert!(
        failed.is_empty(),
        "{} of {} calls failed: {failed:#?}",
        failed.len(),
        ok + failed.len()
    );
    assert!(ok > 10, "only {ok} calls");
}
