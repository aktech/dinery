//! AWS, GCP and Azure accounts granted to one sandbox, through a real
//! dined, the stand-in msb and the real `dine-guest services`, against
//! fake clouds: the control plane mints session credentials and tokens,
//! the sandbox gets only placeholders and dummy keys, its metadata server,
//! identity endpoint and AWS proxy answer with those, the AWS proxy signs
//! with the session credentials, and no real or short-lived secret is in
//! anything the sandbox was given.

use crate::common;
use crate::kube;
use common::fake::World;
use common::guest_bin;
use dine::aws_proxy::sigv4;
use dine_proto::{Request, Response, WorkspaceId};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request as HRequest, Response as HResponse};
use hyper_util::rt::TokioIo;
use kube::Pki;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const AWS_SECRET: &str = "LongLivedAwsSecretKeyEXAMPLE0000000000000";
const SESSION_SECRET: &str = "SessionSecretFromStsEXAMPLE";
const SESSION_TOKEN: &str = "SessionTokenFromStsEXAMPLE";
const GCP_TOKEN: &str = "ya29.real-minted-gcp-token";
const GCP_TOKEN_2: &str = "ya29.real-minted-gcp-token-of-the-second";
const AZURE_SECRET: &str = "azure-client-secret-EXAMPLE";
const AZURE_TOKEN: &str = "real-minted-azure-arm-token";
const AZURE_TOKEN_2: &str = "real-minted-azure-arm-token-of-the-second";

type Seen = Arc<Mutex<Vec<(String, String)>>>;

/// The fake token endpoints: GCP's, Azure's, STS and Resource Manager,
/// on one plain loopback server. Records (path, authorization).
async fn fake_clouds() -> (String, Seen) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let s = s.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: HRequest<Incoming>| {
                    let s = s.clone();
                    async move {
                        let path = req.uri().path().to_owned();
                        let auth = req
                            .headers()
                            .get("authorization")
                            .map(|v| v.to_str().unwrap().to_owned())
                            .unwrap_or_default();
                        s.lock().unwrap().push((path.clone(), auth));
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        let form = String::from_utf8_lossy(&body).to_string();
                        let (ctype, text) = if path == "/gcp/token2" {
                            (
                                "application/json",
                                format!(
                                    r#"{{"access_token":"{GCP_TOKEN_2}","expires_in":3600,"token_type":"Bearer"}}"#
                                ),
                            )
                        } else if path == "/gcp/token" {
                            (
                                "application/json",
                                format!(
                                    r#"{{"access_token":"{GCP_TOKEN}","expires_in":3600,"token_type":"Bearer"}}"#
                                ),
                            )
                        } else if path.starts_with("/v1/projects/") {
                            (
                                "application/json",
                                r#"{"projectNumber":"123456789012"}"#.to_string(),
                            )
                        } else if path.ends_with("/oauth2/v2.0/token") {
                            assert!(
                                form.contains(AZURE_SECRET),
                                "the client secret was not sent"
                            );
                            // Each tenant its own token.
                            let token = match path.contains("-000000000021/") {
                                true => AZURE_TOKEN_2,
                                false => AZURE_TOKEN,
                            };
                            (
                                "application/json",
                                format!(
                                    r#"{{"access_token":"{token}","expires_in":3600,"token_type":"Bearer"}}"#
                                ),
                            )
                        } else {
                            (
                                "text/xml",
                                format!(
                                    "<AssumeRoleResponse><AssumeRoleResult><Credentials><AccessKeyId>{}</AccessKeyId><SecretAccessKey>{SESSION_SECRET}</SecretAccessKey><SessionToken>{SESSION_TOKEN}</SessionToken><Expiration>2040-01-01T00:00:00Z</Expiration></Credentials></AssumeRoleResult></AssumeRoleResponse>",
                                    // Each account its own session identity.
                                    match form.contains("222222222222") {
                                        true => "ASIASECONDEXAMPLE",
                                        false => "ASIASESSIONEXAMPLE",
                                    }
                                ),
                            )
                        };
                        Ok::<_, std::convert::Infallible>(
                            HResponse::builder()
                                .header("content-type", ctype)
                                .body(Full::new(Bytes::from(text)))
                                .unwrap(),
                        )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    (url, seen)
}

/// A fake AWS service over TLS: records the Authorization and session
/// token each request came with, answers a small S3 listing.
async fn fake_aws(pki: &Pki) -> (String, Seen) {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from_pem_slice(pki.server_cert_pem.as_bytes()).unwrap()],
        PrivateKeyDer::from_pem_slice(pki.server_key_pem.as_bytes()).unwrap(),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", l.local_addr().unwrap());
    let seen: Seen = Arc::default();
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let (acceptor, s) = (acceptor.clone(), s.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(c).await else {
                    return;
                };
                let svc = hyper::service::service_fn(move |req: HRequest<Incoming>| {
                    let s = s.clone();
                    async move {
                        let h = |n: &str| {
                            req.headers()
                                .get(n)
                                .map(|v| v.to_str().unwrap().to_owned())
                                .unwrap_or_default()
                        };
                        let auth = h("authorization");
                        s.lock()
                            .unwrap()
                            .push((auth.clone(), h("x-amz-security-token")));
                        let body = req.into_body().collect().await.unwrap().to_bytes();
                        // STS answers the session it was signed with.
                        let text = match String::from_utf8_lossy(&body)
                            .contains("Action=GetCallerIdentity")
                        {
                            true => {
                                let account = match auth.contains("Credential=ASIASECONDEXAMPLE/") {
                                    true => "222222222222",
                                    false => "111111111111",
                                };
                                format!(
                                    "<GetCallerIdentityResponse xmlns=\"https://sts.amazonaws.com/doc/2011-06-15/\"><GetCallerIdentityResult><Arn>arn:aws:sts::{account}:assumed-role/agents/dine</Arn><UserId>AROAEXAMPLE:dine</UserId><Account>{account}</Account></GetCallerIdentityResult><ResponseMetadata><RequestId>00000000-0000-0000-0000-000000000000</RequestId></ResponseMetadata></GetCallerIdentityResponse>"
                                )
                            }
                            false => {
                                "<ListBucketResult><Name>demo-bucket</Name></ListBucketResult>"
                                    .to_owned()
                            }
                        };
                        Ok::<_, std::convert::Infallible>(HResponse::new(Full::new(Bytes::from(
                            text,
                        ))))
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(tls), svc)
                    .await;
            });
        }
    });
    (url, seen)
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn rsa_key_pem(dir: &Path) -> String {
    let f = dir.join("sa.pem");
    let ok = std::process::Command::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:2048",
            "-out",
        ])
        .arg(&f)
        .status()
        .unwrap()
        .success();
    assert!(ok, "openssl genpkey");
    std::fs::read_to_string(f).unwrap()
}

/// Every file under `dir` holding one of `needles`, but msb's own store
/// of the values its proxy swaps in (outside every VM).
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

/// The guest variable `var` as the stand-in msb gave it to the sandbox.
fn guest_var(msb: &Path, ws: &WorkspaceId, var: &str) -> String {
    let active =
        std::fs::read_to_string(msb.join("vms").join(ws.sandbox_name()).join("active")).unwrap();
    active
        .lines()
        .find_map(|l| l.strip_prefix(&format!("E\t{var}\t")))
        .unwrap_or_else(|| panic!("{var} not given:\n{active}"))
        .to_owned()
}

async fn retry<T, F: std::future::Future<Output = Result<T, String>>>(f: impl Fn() -> F) -> T {
    let mut last = String::new();
    for _ in 0..100 {
        match f().await {
            Ok(v) => return v,
            Err(e) => last = e,
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never answered: {last}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandbox_uses_three_clouds_holding_only_placeholders() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (clouds, _seen) = fake_clouds().await;
    let (aws_url, aws_seen) = fake_aws(&pki).await;
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_AWS_STS_URL".into(), format!("{clouds}/")),
        ("DINE_AZURE_AUTHORITY".into(), clouds.clone()),
        ("DINE_GCP_RESOURCE_MANAGER".into(), clouds.clone()),
        ("DINE_AWS_ENDPOINT".into(), aws_url),
        ("DINE_AWS_ENDPOINT_CA".into(), pki.ca_pem.clone()),
    ]);
    w.add_credential();
    let ok = |o: std::process::Output| {
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    ok(w.d.run(
        &[
            "cloud",
            "add",
            "aws",
            "--access-key-id",
            "AKIAIOSFODNN7EXAMPLE",
            "--role-arn",
            "arn:aws:iam::123456789012:role/agents",
            "--service",
            "s3",
            "--region",
            "eu-west-1",
        ],
        &format!("{AWS_SECRET}\n"),
    ));
    let key_pem = rsa_key_pem(&w.d.home);
    let key_file = w.d.home.join("sa.json");
    std::fs::write(
        &key_file,
        serde_json::json!({
            "type": "service_account",
            "project_id": "demo-project",
            "private_key_id": "k1",
            "private_key": key_pem,
            "client_email": "agents@demo-project.iam.gserviceaccount.com",
            "token_uri": format!("{clouds}/gcp/token"),
        })
        .to_string(),
    )
    .unwrap();
    ok(w.d.cli(&[
        "cloud",
        "add",
        "gcp",
        "--key-file",
        &key_file.display().to_string(),
    ]));
    ok(w.d.run(
        &[
            "cloud",
            "add",
            "azure",
            "--tenant-id",
            "00000000-0000-0000-0000-000000000001",
            "--client-id",
            "00000000-0000-0000-0000-000000000002",
            "--subscription-id",
            "00000000-0000-0000-0000-000000000003",
        ],
        &format!("{AZURE_SECRET}\n"),
    ));

    let ports: Vec<(u16, u16)> = [7481, 7482, 7483]
        .iter()
        .map(|p| (*p, free_port()))
        .collect();
    for (p, at) in &ports {
        std::fs::write(w.msb.join(format!("port-{p}")), at.to_string()).unwrap();
    }
    let at = |p: u16| ports.iter().find(|(x, _)| *x == p).unwrap().1;
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "aws-123456789012",
        "--cred",
        "gcp-demo-project",
        "--cred",
        "azure-00000000",
        "hi",
    ]);
    w.wait_running(&id).await;
    let ws = id.workspace.clone();
    let http = reqwest::Client::new();

    // GCP: the metadata server answers the placeholder msb swaps.
    let placeholder = guest_var(&w.msb, &ws, "GOOGLE_OAUTH_ACCESS_TOKEN");
    assert!(placeholder.starts_with("$MSB_"), "{placeholder}");
    assert_eq!(
        guest_var(&w.msb, &ws, "GCE_METADATA_HOST"),
        "127.0.0.1:7482"
    );
    let base = format!("http://127.0.0.1:{}/computeMetadata/v1", at(7482));
    let token: serde_json::Value = retry(|| async {
        let r = http
            .get(format!("{base}/instance/service-accounts/default/token"))
            .header("Metadata-Flavor", "Google")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let t = r.text().await.map_err(|e| e.to_string())?;
        serde_json::from_str::<serde_json::Value>(&t).map_err(|e| format!("{e}: {t}"))
    })
    .await;
    assert_eq!(token["access_token"], placeholder.as_str());
    let number = http
        .get(format!("{base}/project/numeric-project-id"))
        .header("Metadata-Flavor", "Google")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(number, "123456789012");

    // Azure: the identity endpoint answers the placeholder for ARM.
    let header = guest_var(&w.msb, &ws, "IDENTITY_HEADER");
    let arm = guest_var(&w.msb, &ws, "AZURE_TOKEN_ARM");
    let t: serde_json::Value = retry(|| async {
        let r = http
            .get(format!(
                "http://127.0.0.1:{}/msi/token?api-version=2019-08-01&resource=https://management.azure.com/",
                at(7483)
            ))
            .header("X-IDENTITY-HEADER", &header)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let t = r.text().await.map_err(|e| e.to_string())?;
        serde_json::from_str::<serde_json::Value>(&t).map_err(|e| format!("{e}: {t}"))
    })
    .await;
    assert_eq!(t["access_token"], arm.as_str());

    // AWS: a request signed with the sandbox's dummy keys is re-signed
    // with the session credentials STS gave the control plane.
    let fs = w
        .msb
        .join("vms")
        .join(ws.sandbox_name())
        .join("fs/home/dine/.aws");
    let creds = std::fs::read_to_string(fs.join("credentials")).unwrap();
    let field = |k: &str| {
        creds
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{k} = ")))
            .unwrap()
            .to_owned()
    };
    let (dummy_id, dummy_secret) = (field("aws_access_key_id"), field("aws_secret_access_key"));
    let config = std::fs::read_to_string(fs.join("config")).unwrap();
    assert!(
        config.contains("endpoint_url = https://127.0.0.1:7481"),
        "{config}"
    );
    let ca = std::fs::read_to_string(fs.join("dine-ca.pem")).unwrap();
    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(ca.as_bytes()).unwrap()])
        .build()
        .unwrap();
    let host = format!("127.0.0.1:{}", at(7481));
    let status = retry(|| s3_list(&client, &host, &dummy_id, &dummy_secret)).await;
    assert_eq!(status, 200);
    let (auth, token) = aws_seen.lock().unwrap()[0].clone();
    assert!(auth.contains("Credential=ASIASESSIONEXAMPLE/"), "{auth}");
    assert_eq!(token, SESSION_TOKEN);

    // The audit log has each cloud.
    let entries = match w
        .d
        .request(Request::SandboxAudit {
            workspace: ws.clone(),
        })
        .await
    {
        Response::Audit { entries } => entries,
        other => panic!("{other:?}"),
    };
    for service in ["gcp", "azure", "aws"] {
        assert!(
            entries.iter().any(|e| e.service == service),
            "no {service} in {entries:?}"
        );
    }

    // Nothing real or short-lived anywhere the sandbox was given anything.
    let body = key_pem.lines().nth(1).unwrap().to_owned();
    let hits = found_in(
        &w.msb,
        &[
            AWS_SECRET,
            SESSION_SECRET,
            SESSION_TOKEN,
            "ASIASESSIONEXAMPLE",
            GCP_TOKEN,
            &body,
            AZURE_SECRET,
            AZURE_TOKEN,
        ],
    );
    assert!(hits.is_empty(), "{hits:#?}");
}

// A GKE cluster logs in through a GCP account: the control plane makes
// its token from the account, dined's kube proxy sends it, and the
// sandbox, granted only the cluster, holds only its kubeconfig placeholder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_gke_cluster_logs_in_through_its_gcp_account() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (clouds, _) = fake_clouds().await;
    let (api, api_seen) = kube::fake_api(&pki, Some(GCP_TOKEN)).await;
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_GCP_RESOURCE_MANAGER".into(), clouds.clone()),
    ]);
    w.add_credential();
    let key_pem = rsa_key_pem(&w.d.home);
    let key_file = w.d.home.join("sa.json");
    std::fs::write(
        &key_file,
        serde_json::json!({
            "type": "service_account", "project_id": "demo-project", "private_key_id": "k1",
            "private_key": key_pem, "client_email": "agents@demo-project.iam.gserviceaccount.com",
            "token_uri": format!("{clouds}/gcp/token"),
        })
        .to_string(),
    )
    .unwrap();
    let out = w.d.cli(&[
        "cloud",
        "add",
        "gcp",
        "--key-file",
        &key_file.display().to_string(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cfg = w.d.home.join("gke.json");
    std::fs::write(
        &cfg,
        serde_json::json!({
            "current-context": "gke",
            "clusters": [{"name": "c", "cluster": {
                "server": api,
                "certificate-authority-data": data_encoding::BASE64.encode(pki.ca_pem.as_bytes()),
            }}],
            "users": [{"name": "u", "user": {"exec": {
                "apiVersion": "client.authentication.k8s.io/v1beta1",
                "command": "gke-gcloud-auth-plugin",
            }}}],
            "contexts": [{"name": "gke", "context": {"cluster": "c", "user": "u"}}],
        })
        .to_string(),
    )
    .unwrap();
    let out =
        w.d.cli(&["kube", "add", "--kubeconfig", &cfg.display().to_string()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let kube_port = free_port();
    std::fs::write(w.msb.join("port-7480"), kube_port.to_string()).unwrap();
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "kube-gke",
        "hi",
    ]);
    w.wait_running(&id).await;
    let config = std::fs::read_to_string(
        w.msb
            .join("vms")
            .join(id.workspace.sandbox_name())
            .join("fs/home/dine/.kube/config"),
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&config).unwrap();
    let token = v["users"][0]["user"]["token"].as_str().unwrap().to_owned();
    let ca = data_encoding::BASE64
        .decode(
            v["clusters"][0]["cluster"]["certificate-authority-data"]
                .as_str()
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(&ca).unwrap()])
        .build()
        .unwrap();
    let status = retry(|| async {
        client
            .get(format!(
                "https://127.0.0.1:{kube_port}/api/v1/namespaces/dev/pods"
            ))
            .bearer_auth(&token)
            .send()
            .await
            .map(|r| r.status().as_u16())
            .map_err(|e| format!("{e:?}"))
    })
    .await;
    assert_eq!(status, 200);
    let seen = api_seen.lock().unwrap().clone();
    assert_eq!(
        seen[0].authorization.as_deref(),
        Some(&*format!("Bearer {GCP_TOKEN}"))
    );
    let body = key_pem.lines().nth(1).unwrap().to_owned();
    let hits = found_in(&w.msb, &[GCP_TOKEN, &body]);
    assert!(hits.is_empty(), "{hits:#?}");
}

/// Lists a bucket through the sandbox's AWS port, signed with dummy keys
/// `id` and `secret` as the AWS CLI would sign it.
async fn s3_list(
    client: &reqwest::Client,
    host: &str,
    id: &str,
    secret: &str,
) -> Result<u16, String> {
    s3_list_in(client, host, id, secret, "eu-west-1").await
}

/// [`s3_list`], signed for `region`.
async fn s3_list_in(
    client: &reqwest::Client,
    host: &str,
    id: &str,
    secret: &str,
    region: &str,
) -> Result<u16, String> {
    let now = jiff::Timestamp::now();
    let amz = now.strftime("%Y%m%dT%H%M%SZ").to_string();
    let scope = sigv4::Scope {
        date: amz[..8].to_owned(),
        region: region.into(),
        service: "s3".into(),
    };
    let payload = sigv4::hex_sha256(b"");
    let headers = vec![
        ("host".to_string(), host.to_owned()),
        ("x-amz-content-sha256".to_string(), payload.clone()),
        ("x-amz-date".to_string(), amz.clone()),
    ];
    let signed = ["host", "x-amz-content-sha256", "x-amz-date"];
    let canon = sigv4::canonical_request(
        "GET",
        "/demo-bucket",
        "list-type=2",
        &headers,
        &signed,
        &payload,
        true,
    );
    let sig = sigv4::signature(secret, &scope, &sigv4::string_to_sign(&amz, &scope, &canon));
    let r = client
        .get(format!("https://{host}/demo-bucket?list-type=2"))
        .header("x-amz-content-sha256", &payload)
        .header("x-amz-date", &amz)
        .header(
            "authorization",
            format!(
                "AWS4-HMAC-SHA256 Credential={id}/{}, SignedHeaders={}, Signature={sig}",
                scope.path(),
                signed.join(";")
            ),
        )
        .send()
        .await
        .map_err(|e| format!("{e:?}"))?;
    Ok(r.status().as_u16())
}

/// The `key = value` fields of INI file `text`'s section `[section]`.
fn ini_section(text: &str, section: &str) -> Vec<(String, String)> {
    let head = format!("[{section}]");
    text.lines()
        .skip_while(|l| l.trim() != head)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(" = "))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

fn field(fields: &[(String, String)], k: &str) -> String {
    fields
        .iter()
        .find(|(x, _)| x == k)
        .unwrap_or_else(|| panic!("no {k} in {fields:?}"))
        .1
        .clone()
}

/// A dined with fake clouds and the guest's service ports mapped to free
/// ones; returns the world, the AWS fake's record and the port map.
async fn cloud_world(pki: &Pki) -> (World, String, Seen, Vec<(u16, u16)>) {
    let (clouds, _) = fake_clouds().await;
    let (aws_url, aws_seen) = fake_aws(pki).await;
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_AWS_STS_URL".into(), format!("{clouds}/")),
        ("DINE_AZURE_AUTHORITY".into(), clouds.clone()),
        ("DINE_GCP_RESOURCE_MANAGER".into(), clouds.clone()),
        ("DINE_AWS_ENDPOINT".into(), aws_url),
        ("DINE_AWS_ENDPOINT_CA".into(), pki.ca_pem.clone()),
    ]);
    w.add_credential();
    let ports: Vec<(u16, u16)> = [7481, 7482, 7483]
        .iter()
        .map(|p| (*p, free_port()))
        .collect();
    for (p, at) in &ports {
        std::fs::write(w.msb.join(format!("port-{p}")), at.to_string()).unwrap();
    }
    (w, clouds, aws_seen, ports)
}

fn ok(o: std::process::Output) {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

// Two AWS accounts in one sandbox: a named profile each (the first is
// also the default), each profile's dummy keys reach AWS as its own
// account's session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandbox_reaches_two_aws_accounts_each_as_itself() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (w, _, aws_seen, ports) = cloud_world(&pki).await;
    for account in ["111111111111", "222222222222"] {
        ok(w.d.run(
            &[
                "cloud",
                "add",
                "aws",
                "--access-key-id",
                "AKIAIOSFODNN7EXAMPLE",
                "--role-arn",
                &format!("arn:aws:iam::{account}:role/agents"),
                "--region",
                "eu-west-1",
            ],
            &format!("{AWS_SECRET}\n"),
        ));
    }
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "aws-111111111111",
        "--cred",
        "aws-222222222222",
        "hi",
    ]);
    w.wait_running(&id).await;
    let fs = w
        .msb
        .join("vms")
        .join(id.workspace.sandbox_name())
        .join("fs/home/dine/.aws");
    let creds = std::fs::read_to_string(fs.join("credentials")).unwrap();
    let config = std::fs::read_to_string(fs.join("config")).unwrap();
    for profile in ["aws-111111111111", "aws-222222222222"] {
        let c = ini_section(&config, &format!("profile {profile}"));
        assert_eq!(
            field(&c, "endpoint_url"),
            "https://127.0.0.1:7481",
            "{config}"
        );
    }
    assert_eq!(
        ini_section(&creds, "default"),
        ini_section(&creds, "aws-111111111111"),
        "the first account is the default:\n{creds}"
    );
    let ca = std::fs::read_to_string(fs.join("dine-ca.pem")).unwrap();
    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(ca.as_bytes()).unwrap()])
        .build()
        .unwrap();
    let at = ports.iter().find(|(x, _)| *x == 7481).unwrap().1;
    let host = format!("127.0.0.1:{at}");
    for (profile, session) in [
        ("aws-111111111111", "ASIASESSIONEXAMPLE"),
        ("aws-222222222222", "ASIASECONDEXAMPLE"),
    ] {
        let c = ini_section(&creds, profile);
        let (kid, secret) = (
            field(&c, "aws_access_key_id"),
            field(&c, "aws_secret_access_key"),
        );
        let status = retry(|| s3_list(&client, &host, &kid, &secret)).await;
        assert_eq!(status, 200, "{profile}");
        let (auth, _) = aws_seen.lock().unwrap().last().unwrap().clone();
        assert!(
            auth.contains(&format!("Credential={session}/")),
            "{profile}: {auth}"
        );
    }
    let hits = found_in(&w.msb, &[AWS_SECRET, SESSION_SECRET, SESSION_TOKEN]);
    assert!(hits.is_empty(), "{hits:#?}");
}

/// An HTTP stand-in answering every request with `status` and `body`.
async fn answer(status: u16, body: String) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let _ = s.read(&mut buf).await;
                let out = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
            });
        }
    });
    url
}

// An account connected with Connect AWS (IAM Roles Anywhere) is not tied
// to the region its trust anchor lives in: the sandbox's profile names a
// region only as the default, and a call signed for any region goes to
// AWS signed for that region with the Roles Anywhere session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_roles_anywhere_account_reaches_every_region_from_a_sandbox() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (clouds, _) = fake_clouds().await;
    let (aws_url, aws_seen) = fake_aws(&pki).await;
    let created = r#"{"credentialSet":[{"credentials":{"accessKeyId":"ASIAROLESANYWHERE","secretAccessKey":"RolesAnywhereSessionSecretEXAMPLE","sessionToken":"RolesAnywhereSessionTokenEXAMPLE","expiration":"2099-01-01T00:00:00Z"}}]}"#;
    let callback_port = free_port();
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_AWS_STS_URL".into(), format!("{clouds}/")),
        ("DINE_AWS_ENDPOINT".into(), aws_url),
        ("DINE_AWS_ENDPOINT_CA".into(), pki.ca_pem.clone()),
        (
            "DINE_AWS_ROLESANYWHERE_URL".into(),
            answer(201, created.into()).await,
        ),
        (
            "DINE_CONNECT_CALLBACK_PORT".into(),
            callback_port.to_string(),
        ),
        ("DINE_CONNECT_CALLBACK_HOST".into(), "127.0.0.1".into()),
    ]);
    // The relay host's callback, a process of its own.
    struct Kill(std::process::Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _callback = Kill(
        std::process::Command::new(common::BIN)
            .args(["relay", "callback", "--listen"])
            .arg(format!("127.0.0.1:{callback_port}"))
            .args(["--host", "127.0.0.1", "--dir"])
            .arg(w.d.home.join("data/connect-callback"))
            .spawn()
            .unwrap(),
    );
    w.add_credential();
    let ports: Vec<(u16, u16)> = [7481, 7482, 7483]
        .iter()
        .map(|p| (*p, free_port()))
        .collect();
    for (p, at) in &ports {
        std::fs::write(w.msb.join(format!("port-{p}")), at.to_string()).unwrap();
    }

    // Connect AWS, as the card does, and the stack reporting back.
    let template = answer(200, dine::rolesanywhere::TEMPLATE.into()).await;
    assert!(matches!(
        w.d.request(Request::AwsTemplateSet {
            url: format!("{template}/dine-aws.yaml")
        })
        .await,
        Response::Ok
    ));
    let (id, q) = retry(|| async {
        match w
            .d
            .request(Request::AwsConnectBegin {
                region: "us-east-1".into(),
                policies: vec!["arn:aws:iam::aws:policy/ReadOnlyAccess".into()],
            })
            .await
        {
            Response::AwsConnectStart { id, url } => {
                let q = url
                    .split_once("#/stacks/quickcreate?")
                    .unwrap()
                    .1
                    .to_owned();
                let q: std::collections::HashMap<String, String> =
                    form_urlencoded::parse(q.as_bytes()).into_owned().collect();
                Ok((id, q))
            }
            other => Err(format!("{other:?}")),
        }
    })
    .await;
    let report = serde_json::json!({
        "code": q["param_ConnectCode"],
        "trust_anchor_arn": "arn:aws:rolesanywhere:us-east-1:333333333333:trust-anchor/ta",
        "profile_arn": "arn:aws:rolesanywhere:us-east-1:333333333333:profile/p",
        "role_arn": "arn:aws:iam::333333333333:role/dine-agents",
    })
    .to_string();
    assert_eq!(
        common::pinned::send(
            callback_port,
            &q["param_CallbackPin"],
            common::pinned::post("/dine/aws-connect", &report)
        )
        .await,
        Ok(202)
    );
    retry(|| async {
        match w
            .d
            .request(Request::AwsConnectStatus { id: id.clone() })
            .await
        {
            Response::AwsConnectState { state, .. } if state == "connected" => Ok(()),
            other => Err(format!("{other:?}")),
        }
    })
    .await;

    let agent = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "aws-333333333333",
        "hi",
    ]);
    w.wait_running(&agent).await;
    let fs = w
        .msb
        .join("vms")
        .join(agent.workspace.sandbox_name())
        .join("fs/home/dine/.aws");
    let creds = std::fs::read_to_string(fs.join("credentials")).unwrap();
    let config = std::fs::read_to_string(fs.join("config")).unwrap();
    // A default for tools that need one, not a limit.
    assert_eq!(
        field(&ini_section(&config, "profile aws-333333333333"), "region"),
        "us-east-1",
        "{config}"
    );
    let ca = std::fs::read_to_string(fs.join("dine-ca.pem")).unwrap();
    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(ca.as_bytes()).unwrap()])
        .build()
        .unwrap();
    let host = format!(
        "127.0.0.1:{}",
        ports.iter().find(|(x, _)| *x == 7481).unwrap().1
    );
    let c = ini_section(&creds, "aws-333333333333");
    let (kid, secret) = (
        field(&c, "aws_access_key_id"),
        field(&c, "aws_secret_access_key"),
    );
    for region in ["us-east-1", "eu-west-1", "ap-southeast-2"] {
        let status = retry(|| s3_list_in(&client, &host, &kid, &secret, region)).await;
        assert_eq!(status, 200, "{region}");
        let (auth, token) = aws_seen.lock().unwrap().last().unwrap().clone();
        assert!(
            auth.contains("Credential=ASIAROLESANYWHERE/")
                && auth.contains(&format!("/{region}/s3/aws4_request")),
            "{region}: {auth}"
        );
        assert_eq!(token, "RolesAnywhereSessionTokenEXAMPLE");
    }
    let hits = found_in(
        &w.msb,
        &[
            "RolesAnywhereSessionSecretEXAMPLE",
            "RolesAnywhereSessionTokenEXAMPLE",
        ],
    );
    assert!(hits.is_empty(), "{hits:#?}");
}

/// msb's hash prefix of the value it holds for placeholder `p`, as the
/// stand-in msb logs it.
fn msb_value_hash(msb: &Path, p: &str) -> String {
    let name = p.strip_prefix("$MSB_").unwrap();
    let events = std::fs::read_to_string(msb.join("events")).unwrap();
    events
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix(&format!("secret-value {name} ")))
        .unwrap_or_else(|| panic!("msb was given no value for {name}"))
        .to_owned()
}

fn hash16(v: &str) -> String {
    use sha2::Digest;
    let h = sha2::Sha256::digest(v.as_bytes());
    h.iter().map(|b| format!("{b:02x}")).collect::<String>()[..16].to_owned()
}

// Two GCP service accounts in one sandbox: the metadata server lists
// both, each email's token is its own placeholder that msb swaps for that
// account's token, and gcloud has a configuration per account.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandbox_reaches_two_gcp_accounts_each_as_itself() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (w, clouds, _, ports) = cloud_world(&pki).await;
    let key_pem = rsa_key_pem(&w.d.home);
    for (project, token) in [("demo-project", "token"), ("other-project", "token2")] {
        let key_file = w.d.home.join(format!("{project}.json"));
        std::fs::write(
            &key_file,
            serde_json::json!({
                "type": "service_account", "project_id": project, "private_key_id": "k1",
                "private_key": key_pem,
                "client_email": format!("agents@{project}.iam.gserviceaccount.com"),
                "token_uri": format!("{clouds}/gcp/{token}"),
            })
            .to_string(),
        )
        .unwrap();
        ok(w.d.cli(&[
            "cloud",
            "add",
            "gcp",
            "--key-file",
            &key_file.display().to_string(),
        ]));
    }
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "gcp-demo-project",
        "--cred",
        "gcp-other-project",
        "hi",
    ]);
    w.wait_running(&id).await;
    let ws = id.workspace.clone();
    let at = ports.iter().find(|(x, _)| *x == 7482).unwrap().1;
    let base = format!("http://127.0.0.1:{at}/computeMetadata/v1");
    let http = reqwest::Client::new();
    let get = |path: String| {
        let (http, url) = (http.clone(), format!("{base}/{path}"));
        async move {
            let r = http
                .get(url)
                .header("Metadata-Flavor", "Google")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            r.text().await.map_err(|e| e.to_string())
        }
    };
    let listed = retry(|| get("instance/service-accounts/".into())).await;
    let token_of = |who: &str| {
        let get = &get;
        let path = format!("instance/service-accounts/{who}/token");
        async move {
            let t = retry(|| get(path.clone())).await;
            let v: serde_json::Value = serde_json::from_str(&t).expect(&t);
            v["access_token"].as_str().unwrap().to_owned()
        }
    };
    let mut seen = Vec::new();
    for (project, real) in [("demo-project", GCP_TOKEN), ("other-project", GCP_TOKEN_2)] {
        let email = format!("agents@{project}.iam.gserviceaccount.com");
        assert!(listed.contains(&format!("{email}/")), "{listed}");
        let p = token_of(&email).await;
        assert!(p.starts_with("$MSB_"), "{p}");
        assert_eq!(msb_value_hash(&w.msb, &p), hash16(real), "{email}");
        seen.push(p);
        let conf = std::fs::read_to_string(w.msb.join("vms").join(ws.sandbox_name()).join(
            format!("fs/home/dine/.config/gcloud/configurations/config_gcp-{project}"),
        ))
        .unwrap();
        let core = ini_section(&conf, "core");
        assert_eq!(field(&core, "account"), email, "{conf}");
        assert_eq!(field(&core, "project"), project, "{conf}");
    }
    assert_ne!(seen[0], seen[1]);
    assert_eq!(
        token_of("default").await,
        seen[0],
        "the first is the default"
    );
    assert_eq!(
        guest_var(&w.msb, &ws, "CLOUDSDK_ACTIVE_CONFIG_NAME"),
        "gcp-demo-project"
    );
    let hits = found_in(&w.msb, &[GCP_TOKEN, GCP_TOKEN_2]);
    assert!(hits.is_empty(), "{hits:#?}");
}

// Two Azure service principals in one sandbox: the identity endpoint
// answers each by its client_id (the first when none is named) with a
// placeholder of its own, which msb swaps for that account's token.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sandbox_reaches_two_azure_accounts_each_as_itself() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (w, _, _, ports) = cloud_world(&pki).await;
    for n in ["1", "2"] {
        ok(w.d.run(
            &[
                "cloud",
                "add",
                "azure",
                "--tenant-id",
                &format!("00000000-0000-0000-0000-0000000000{n}1"),
                "--client-id",
                &format!("00000000-0000-0000-0000-0000000000{n}2"),
                "--subscription-id",
                &format!("{n}{n}{n}{n}{n}{n}{n}{n}-0000-0000-0000-000000000003"),
            ],
            &format!("{AZURE_SECRET}\n"),
        ));
    }
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "azure-11111111",
        "--cred",
        "azure-22222222",
        "hi",
    ]);
    w.wait_running(&id).await;
    let ws = id.workspace.clone();
    let header = guest_var(&w.msb, &ws, "IDENTITY_HEADER");
    let at = ports.iter().find(|(x, _)| *x == 7483).unwrap().1;
    let http = reqwest::Client::new();
    let token = |client_id: Option<&str>| {
        let mut url = format!(
            "http://127.0.0.1:{at}/msi/token?api-version=2019-08-01&resource=https://management.azure.com/"
        );
        if let Some(c) = client_id {
            url.push_str(&format!("&client_id={c}"));
        }
        let (http, header) = (http.clone(), header.clone());
        async move {
            retry(|| async {
                let r = http
                    .get(&url)
                    .header("X-IDENTITY-HEADER", &header)
                    .send()
                    .await
                    .map_err(|e| e.to_string())?;
                let t = r.text().await.map_err(|e| e.to_string())?;
                let v: serde_json::Value =
                    serde_json::from_str(&t).map_err(|e| format!("{e}: {t}"))?;
                v["access_token"]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| t.clone())
            })
            .await
        }
    };
    let first = token(Some("00000000-0000-0000-0000-000000000012")).await;
    let second = token(Some("00000000-0000-0000-0000-000000000022")).await;
    assert_ne!(first, second);
    // Resource Manager's tokens go in through dine's API guard, each
    // placeholder its own account's (`tests/api_guard*.rs`); msb is given
    // none of them.
    let events = std::fs::read_to_string(w.msb.join("events")).unwrap();
    for p in [&first, &second] {
        let name = p.strip_prefix("$MSB_").unwrap();
        assert!(
            !events.contains(&format!("secret-value {name} ")),
            "msb holds {name}"
        );
    }
    assert_eq!(token(None).await, first, "the first is the default");
    assert_eq!(
        guest_var(&w.msb, &ws, "AZURE_TOKEN_ARM_AZURE_22222222"),
        second
    );
    let hits = found_in(&w.msb, &[AZURE_SECRET, AZURE_TOKEN, AZURE_TOKEN_2]);
    assert!(hits.is_empty(), "{hits:#?}");
}

// The real AWS CLI v2, as the base image installs it, with only the files
// a sandbox granted two accounts gets: `aws --profile NAME sts
// get-caller-identity` answers each account's own identity through dined.
// Set DINE_TEST_AWS_CLI to the `aws` binary; without it this is skipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_aws_cli_reaches_each_profile_as_its_own_account() {
    let Ok(aws) = std::env::var("DINE_TEST_AWS_CLI") else {
        eprintln!("DINE_TEST_AWS_CLI is not set: skipped");
        return;
    };
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let (w, _, _, ports) = cloud_world(&pki).await;
    for account in ["111111111111", "222222222222"] {
        ok(w.d.run(
            &[
                "cloud",
                "add",
                "aws",
                "--access-key-id",
                "AKIAIOSFODNN7EXAMPLE",
                "--role-arn",
                &format!("arn:aws:iam::{account}:role/agents"),
                "--region",
                "eu-west-1",
            ],
            &format!("{AWS_SECRET}\n"),
        ));
    }
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "aws-111111111111",
        "--cred",
        "aws-222222222222",
        "hi",
    ]);
    w.wait_running(&id).await;
    let fs = w
        .msb
        .join("vms")
        .join(id.workspace.sandbox_name())
        .join("fs/home/dine/.aws");
    let at = ports.iter().find(|(x, _)| *x == 7481).unwrap().1;
    // The guest's paths and port, as this machine reaches them.
    let caller = |profile: &str| {
        let (aws, fs, profile) = (aws.clone(), fs.clone(), profile.to_owned());
        async move {
            let o = tokio::process::Command::new(&aws)
                .args([
                    "--profile",
                    &profile,
                    "sts",
                    "get-caller-identity",
                    "--output",
                    "json",
                ])
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("HOME", fs.parent().unwrap())
                .env("AWS_CONFIG_FILE", fs.join("config"))
                .env("AWS_SHARED_CREDENTIALS_FILE", fs.join("credentials"))
                .env("AWS_CA_BUNDLE", fs.join("dine-ca.pem"))
                .env("AWS_ENDPOINT_URL", format!("https://127.0.0.1:{at}"))
                .output()
                .await
                .map_err(|e| e.to_string())?;
            match o.status.success() {
                true => Ok(String::from_utf8_lossy(&o.stdout).to_string()),
                false => Err(String::from_utf8_lossy(&o.stderr).to_string()),
            }
        }
    };
    for (profile, account) in [
        ("aws-111111111111", "111111111111"),
        ("aws-222222222222", "222222222222"),
        ("default", "111111111111"),
    ] {
        let out = retry(|| caller(profile)).await;
        let v: serde_json::Value = serde_json::from_str(&out).expect(&out);
        assert_eq!(v["Account"], account, "{profile}: {out}");
    }
}
