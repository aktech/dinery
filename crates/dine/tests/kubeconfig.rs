//! Reading one context out of a kubeconfig: the server, its CA, and the
//! token or client certificate, from inline data or from files beside it.

use dine::kubeconfig::{KubeAuth, parse};

const CA: &str = "-----BEGIN CERTIFICATE-----\nMIIBCA==\n-----END CERTIFICATE-----\n";

fn b64(s: &str) -> String {
    data_encoding::BASE64.encode(s.as_bytes())
}

fn config() -> String {
    format!(
        r#"apiVersion: v1
kind: Config
current-context: prod
clusters:
- name: dev-cluster
  cluster:
    server: https://dev.example.com:6443
    certificate-authority-data: {ca}
- name: prod-cluster
  cluster:
    server: "https://prod.example.com"
contexts:
- name: dev
  context:
    cluster: dev-cluster
    user: dev-user
    namespace: web
- name: prod
  context:
    cluster: prod-cluster
    user: prod-user
users:
- name: dev-user
  user:
    token: dev-token-123
- name: prod-user
  user:
    client-certificate-data: {cert}
    client-key-data: {key}
"#,
        ca = b64(CA),
        cert = b64("CERT PEM"),
        key = b64("KEY PEM"),
    )
}

#[test]
fn a_named_context_gives_its_server_ca_token_and_namespace() {
    let c = parse(&config(), Some("dev"), None).unwrap();
    assert_eq!(c.name, "dev");
    assert_eq!(c.server, "https://dev.example.com:6443");
    assert_eq!(c.ca.as_deref(), Some(CA));
    assert_eq!(c.auth, KubeAuth::Token("dev-token-123".into()));
    assert_eq!(c.namespace.as_deref(), Some("web"));
}

#[test]
fn without_a_name_the_current_context_is_read() {
    let c = parse(&config(), None, None).unwrap();
    assert_eq!(c.name, "prod");
    assert_eq!(c.server, "https://prod.example.com");
    assert_eq!(c.ca, None);
    assert_eq!(
        c.auth,
        KubeAuth::ClientCert {
            cert_pem: "CERT PEM".into(),
            key_pem: "KEY PEM".into()
        }
    );
}

#[test]
fn files_beside_the_kubeconfig_are_read_only_when_allowed() {
    let d = std::env::temp_dir().join(format!("dine-kubeconfig-{}", std::process::id()));
    std::fs::create_dir_all(d.join("pki")).unwrap();
    std::fs::write(d.join("pki/ca.crt"), CA).unwrap();
    std::fs::write(d.join("pki/me.crt"), "CERT FILE").unwrap();
    std::fs::write(d.join("pki/me.key"), "KEY FILE").unwrap();
    let text = r#"
clusters:
- name: c
  cluster: {server: "https://10.0.0.1:6443", certificate-authority: pki/ca.crt}
contexts:
- name: x
  context: {cluster: c, user: u}
users:
- name: u
  user: {client-certificate: pki/me.crt, client-key: pki/me.key}
"#;
    let c = parse(text, Some("x"), Some(&d)).unwrap();
    assert_eq!(c.ca.as_deref(), Some(CA));
    assert_eq!(
        c.auth,
        KubeAuth::ClientCert {
            cert_pem: "CERT FILE".into(),
            key_pem: "KEY FILE".into()
        }
    );
    let e = parse(text, Some("x"), None).unwrap_err();
    assert!(e.contains("file"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn what_dine_cannot_keep_safe_is_refused_with_the_reason() {
    let e = parse(&config(), Some("staging"), None).unwrap_err();
    assert!(
        e.contains("dev") && e.contains("prod"),
        "lists the contexts: {e}"
    );

    let insecure = config().replace(
        "server: https://dev.example.com:6443",
        "server: https://dev.example.com:6443\n    insecure-skip-tls-verify: true",
    );
    let e = parse(&insecure, Some("dev"), None).unwrap_err();
    assert!(e.contains("insecure-skip-tls-verify"), "{e}");

    let http = config().replace("https://dev.example.com:6443", "http://dev.example.com");
    let e = parse(&http, Some("dev"), None).unwrap_err();
    assert!(e.contains("https"), "{e}");

    let exec = config().replace(
        "    token: dev-token-123",
        "    exec:\n      apiVersion: client.authentication.k8s.io/v1beta1\n      command: my-plugin",
    );
    let e = parse(&exec, Some("dev"), None).unwrap_err();
    assert!(e.contains("my-plugin"), "{e}");

    let basic = config().replace(
        "    token: dev-token-123",
        "    username: admin\n    password: pw",
    );
    assert!(parse(&basic, Some("dev"), None).is_err());
    assert!(parse("::: not yaml", None, None).is_err());
}

#[test]
fn the_flattened_form_reads_back_the_same_without_files() {
    let c = parse(&config(), Some("prod"), None).unwrap();
    let again = parse(&c.to_kubeconfig(), None, None).unwrap();
    assert_eq!(again, c);
}

fn exec_config(command: &str, args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|a| format!("\"{a}\"")).collect();
    format!(
        r#"
clusters:
- name: c
  cluster: {{server: "https://ABC.gr7.eu-west-1.eks.amazonaws.com", certificate-authority-data: {ca}}}
contexts:
- name: x
  context: {{cluster: c, user: u}}
users:
- name: u
  user:
    exec:
      apiVersion: client.authentication.k8s.io/v1beta1
      command: {command}
      args: [{args}]
"#,
        ca = b64(CA),
        args = args.join(", ")
    )
}

#[test]
fn eks_gke_and_aks_plugins_become_cloud_logins() {
    use dine::kubeconfig::CloudLogin;
    let eks = parse(
        &exec_config(
            "aws",
            &[
                "--region",
                "eu-west-1",
                "eks",
                "get-token",
                "--cluster-name",
                "prod",
            ],
        ),
        Some("x"),
        None,
    )
    .unwrap();
    assert_eq!(
        eks.auth,
        KubeAuth::Cloud(CloudLogin::Eks {
            cluster: "prod".into(),
            region: "eu-west-1".into()
        })
    );
    let eks2 = parse(
        &exec_config("aws-iam-authenticator", &["token", "-i", "prod"]),
        Some("x"),
        None,
    )
    .unwrap();
    assert!(
        matches!(eks2.auth, KubeAuth::Cloud(CloudLogin::Eks { ref cluster, .. }) if cluster == "prod")
    );
    let gke = parse(&exec_config("gke-gcloud-auth-plugin", &[]), Some("x"), None).unwrap();
    assert_eq!(gke.auth, KubeAuth::Cloud(CloudLogin::Gke));
    let aks = parse(
        &exec_config(
            "kubelogin",
            &[
                "get-token",
                "--login",
                "azurecli",
                "--server-id",
                "6dae42f8-4368-4678-94ff-3960e28e3630",
            ],
        ),
        Some("x"),
        None,
    )
    .unwrap();
    assert_eq!(
        aks.auth,
        KubeAuth::Cloud(CloudLogin::Aks {
            server_id: "6dae42f8-4368-4678-94ff-3960e28e3630".into()
        })
    );
    // Any other plugin is still refused.
    assert!(parse(&exec_config("my-plugin", &[]), Some("x"), None).is_err());
    // A cloud login reads back the same from the flattened form.
    assert_eq!(parse(&eks.to_kubeconfig(), None, None).unwrap(), eks);
}
