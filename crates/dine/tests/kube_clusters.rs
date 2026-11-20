//! Kubernetes clusters through a real dined and `dine kube`: a context
//! imported from a kubeconfig (files beside it read by the CLI), kept
//! sealed on the control plane, listed with its server and limits, limits
//! changed, and removed. The token and the client key are in no file
//! dined keeps and in no answer.

use crate::common;
use common::fake::World;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::Path;

async fn clusters(w: &World) -> Vec<CredentialInfo> {
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => credentials
            .into_iter()
            .filter(|c| c.kube.is_some())
            .collect(),
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

fn anywhere(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            anywhere(&p, needle)
        } else {
            std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
        }
    })
}

fn ok(o: &std::process::Output) -> String {
    assert!(
        o.status.success(),
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

const TOKEN: &str = "kube-token-5f0c2a9b7e1d4c3a";
const KEY: &str = "-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIKUBE0KEY0SECRET0VALUE\n-----END EC PRIVATE KEY-----\n";

fn write_kubeconfig(dir: &Path) -> String {
    std::fs::create_dir_all(dir.join("pki")).unwrap();
    std::fs::write(dir.join("pki/me.key"), KEY).unwrap();
    std::fs::write(
        dir.join("pki/me.crt"),
        "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n",
    )
    .unwrap();
    let f = dir.join("config");
    std::fs::write(
        &f,
        format!(
            r#"apiVersion: v1
kind: Config
current-context: dev
clusters:
- name: dev
  cluster:
    server: https://dev.example.com:6443
- name: lab
  cluster:
    server: https://10.1.2.3:6443
contexts:
- name: dev
  context: {{cluster: dev, user: deployer, namespace: web}}
- name: lab
  context: {{cluster: lab, user: admin}}
users:
- name: deployer
  user: {{token: {TOKEN}}}
- name: admin
  user: {{client-certificate: pki/me.crt, client-key: pki/me.key}}
"#
        ),
    )
    .unwrap();
    f.display().to_string()
}

#[tokio::test]
async fn a_context_is_imported_sealed_and_listed_with_its_limits() {
    let w = World::start();
    let file = write_kubeconfig(&w.d.home.join("kube"));
    let out = ok(&w.d.cli(&[
        "kube",
        "add",
        "--kubeconfig",
        &file,
        "--context",
        "dev",
        "--namespace",
        "web",
        "--namespace",
        "jobs",
        "--read-only",
    ]));
    assert!(out.contains("kube-dev"), "{out}");
    ok(&w.d.cli(&[
        "kube",
        "add",
        "--kubeconfig",
        &file,
        "--context",
        "lab",
        "--name",
        "lab-cluster",
    ]));

    let cs = clusters(&w).await;
    assert_eq!(cs.len(), 2);
    let dev = cs.iter().find(|c| c.id == "kube-dev").unwrap();
    let k = dev.kube.as_ref().unwrap();
    assert_eq!(k.context, "dev");
    assert_eq!(k.server, "https://dev.example.com:6443");
    assert_eq!(k.auth, "token");
    assert_eq!(k.namespace.as_deref(), Some("web"));
    assert_eq!(k.namespaces, ["web", "jobs"]);
    assert!(k.read_only);
    // Never anyone's default, and no HTTP host gets it through msb.
    assert!(!dev.grant_by_default && dev.hosts.is_empty());
    let lab = cs
        .iter()
        .find(|c| c.id == "lab-cluster")
        .unwrap()
        .kube
        .as_ref()
        .unwrap();
    assert_eq!(lab.auth, "client certificate");
    assert!(lab.namespaces.is_empty() && !lab.read_only);

    let ls = ok(&w.d.cli(&["kube", "ls"]));
    assert!(
        ls.contains("kube-dev")
            && ls.contains("https://dev.example.com:6443")
            && ls.contains("web, jobs")
            && ls.contains("read-only"),
        "{ls}"
    );

    // Limits change without the kubeconfig again.
    ok(&w
        .d
        .cli(&["kube", "limits", "kube-dev", "--namespace", "web"]));
    let k = clusters(&w)
        .await
        .into_iter()
        .find(|c| c.id == "kube-dev")
        .unwrap()
        .kube
        .unwrap();
    assert_eq!(k.namespaces, ["web"]);
    assert!(!k.read_only);
    let bad = w.d.run(
        &[
            "kube",
            "limits",
            "kube-dev",
            "--namespace",
            "Not_A_Namespace",
        ],
        "",
    );
    assert!(!bad.status.success());

    // The token and the client key are in no file dined keeps, no answer, no log.
    let data = w.d.home.join("data");
    assert!(!anywhere(&data, TOKEN.as_bytes()));
    assert!(!anywhere(&data, b"KUBE0KEY0SECRET0VALUE"));
    let listed = serde_json::to_string(&clusters(&w).await).unwrap();
    assert!(!listed.contains(TOKEN) && !listed.contains("KUBE0KEY"));
    assert!(!w.d.log().contains(TOKEN));

    ok(&w.d.cli(&["kube", "rm", "lab-cluster"]));
    assert_eq!(clusters(&w).await.len(), 1);
}

#[tokio::test]
async fn a_kubeconfig_dine_cannot_keep_safe_is_refused_with_the_reason() {
    let w = World::start();
    let dir = w.d.home.join("kube");
    let file = write_kubeconfig(&dir);
    let out = w.d.run(
        &["kube", "add", "--kubeconfig", &file, "--context", "staging"],
        "",
    );
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("dev") && err.contains("lab"), "{err}");

    // A kubeconfig sent to dined directly may not name files on its machine.
    let text = std::fs::read_to_string(&file).unwrap();
    let r =
        w.d.request(Request::KubeAdd {
            name: None,
            kubeconfig: text,
            context: Some("lab".into()),
            namespaces: vec![],
            read_only: false,
            cloud: None,
        })
        .await;
    assert!(
        matches!(&r, Response::Error { message } if message.contains("file")),
        "{r:?}"
    );
    assert!(clusters(&w).await.is_empty());
}
