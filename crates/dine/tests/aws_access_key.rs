//! An AWS account added with only an access key (no role): its sandbox
//! reaches every AWS API. The control plane mints GetSessionToken session
//! credentials for most calls, but AWS refuses IAM calls made with those
//! (and most STS calls) unless they carry MFA. dine signs those few with
//! the long-lived key on the control plane, which a worker reaches over
//! the fleet link; the key never leaves the control plane and nothing
//! real enters the sandbox. The fake AWS here refuses session tokens for
//! IAM, as AWS does.

use crate::common;
use crate::kube;
use common::fake::World;
use common::fleet::fleet_env;
use common::guest_bin;
use dine::aws_proxy::sigv4;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request as HRequest, Response as HResponse};
use hyper_util::rt::TokioIo;
use kube::Pki;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const KEY_ID: &str = "AKIAIOSFODNN7EXAMPLE";
const AWS_SECRET: &str = "LongLivedAwsSecretKeyEXAMPLE0000000000000";
const SESSION_ID: &str = "ASIASESSIONEXAMPLE";
const SESSION_SECRET: &str = "SessionSecretFromStsEXAMPLE";
const SESSION_TOKEN: &str = "SessionTokenFromStsEXAMPLE";

/// (service signed for, Authorization, x-amz-security-token) of each
/// request AWS got.
type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

async fn serve_plain<F, Fut>(f: F) -> String
where
    F: Fn(HRequest<Incoming>) -> Fut + Clone + Send + 'static,
    Fut: std::future::Future<Output = HResponse<Full<Bytes>>> + Send,
{
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let f = f.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req| {
                    let f = f.clone();
                    async move { Ok::<_, std::convert::Infallible>(f(req).await) }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(c), svc)
                    .await;
            });
        }
    });
    url
}

/// STS answering GetSessionToken, as it does for an access key.
async fn fake_sts() -> String {
    serve_plain(|req: HRequest<Incoming>| async move {
        let body = req.into_body().collect().await.unwrap().to_bytes();
        assert!(
            String::from_utf8_lossy(&body).contains("Action=GetSessionToken"),
            "an access-key account is minted with GetSessionToken"
        );
        HResponse::new(Full::new(Bytes::from(format!(
            "<GetSessionTokenResponse><GetSessionTokenResult><Credentials><AccessKeyId>{SESSION_ID}</AccessKeyId><SecretAccessKey>{SESSION_SECRET}</SecretAccessKey><SessionToken>{SESSION_TOKEN}</SessionToken><Expiration>2040-01-01T00:00:00Z</Expiration></Credentials></GetSessionTokenResult></GetSessionTokenResponse>"
        ))))
    })
    .await
}

/// AWS as it treats GetSessionToken credentials without MFA: IAM refuses
/// them with InvalidClientTokenId, S3 takes them.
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
                        let (auth, token) = (h("authorization"), h("x-amz-security-token"));
                        let service = auth
                            .split_once("Credential=")
                            .and_then(|(_, r)| r.split('/').nth(3))
                            .unwrap_or_default()
                            .to_owned();
                        s.lock()
                            .unwrap()
                            .push((service.clone(), auth.clone(), token.clone()));
                        let (status, text) = match service.as_str() {
                            "iam" if !token.is_empty() => (
                                403,
                                "<ErrorResponse><Error><Type>Sender</Type><Code>InvalidClientTokenId</Code><Message>The security token included in the request is invalid</Message></Error></ErrorResponse>".to_owned(),
                            ),
                            "iam" => (
                                200,
                                // Echoes the key it was signed with, as a
                                // careless error might: dine masks it.
                                format!("<ListUsersResponse><ListUsersResult><Users><member><UserName>alice</UserName></member></Users></ListUsersResult><Signed>{auth}</Signed></ListUsersResponse>"),
                            ),
                            _ => (
                                200,
                                "<ListBucketResult><Name>demo-bucket</Name></ListBucketResult>".to_owned(),
                            ),
                        };
                        Ok::<_, std::convert::Infallible>(
                            HResponse::builder()
                                .status(status)
                                .body(Full::new(Bytes::from(text)))
                                .unwrap(),
                        )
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

/// The guest's AWS port on a free port of this machine.
fn map_aws_port(msb: &Path) -> u16 {
    let at = free_port();
    std::fs::write(msb.join("port-7481"), at.to_string()).unwrap();
    at
}

fn env(sts: &str, aws: &str, pki: &Pki) -> Vec<(String, String)> {
    vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
        ("DINE_AWS_STS_URL".into(), format!("{sts}/")),
        ("DINE_AWS_ENDPOINT".into(), aws.to_owned()),
        ("DINE_AWS_ENDPOINT_CA".into(), pki.ca_pem.clone()),
    ]
}

/// One request through the sandbox's AWS port, signed with dummy keys
/// `id` and `secret` as the AWS CLI signs it: a form POST for a query API,
/// or a GET for S3. Returns status and body.
async fn call(
    client: &reqwest::Client,
    host: &str,
    (id, secret): (&str, &str),
    service: &str,
    region: &str,
    form: Option<&str>,
) -> Result<(u16, String), String> {
    let amz = jiff::Timestamp::now()
        .strftime("%Y%m%dT%H%M%SZ")
        .to_string();
    let scope = sigv4::Scope {
        date: amz[..8].to_owned(),
        region: region.into(),
        service: service.into(),
    };
    let body = form.unwrap_or("").as_bytes().to_vec();
    let payload = sigv4::hex_sha256(&body);
    let (method, path, query) = match form {
        Some(_) => ("POST", "/", ""),
        None => ("GET", "/demo-bucket", "list-type=2"),
    };
    let mut headers = vec![
        ("host".to_string(), host.to_owned()),
        ("x-amz-content-sha256".to_string(), payload.clone()),
        ("x-amz-date".to_string(), amz.clone()),
    ];
    let mut signed = vec!["host", "x-amz-content-sha256", "x-amz-date"];
    if form.is_some() {
        headers.insert(
            0,
            (
                "content-type".into(),
                "application/x-www-form-urlencoded; charset=utf-8".into(),
            ),
        );
        signed.insert(0, "content-type");
    }
    let canon = sigv4::canonical_request(
        method,
        path,
        query,
        &headers,
        &signed,
        &payload,
        service == "s3",
    );
    let sig = sigv4::signature(secret, &scope, &sigv4::string_to_sign(&amz, &scope, &canon));
    let url = match query {
        "" => format!("https://{host}{path}"),
        q => format!("https://{host}{path}?{q}"),
    };
    let mut r = client
        .request(method.parse().unwrap(), url)
        .header("x-amz-content-sha256", &payload)
        .header("x-amz-date", &amz)
        .header(
            "authorization",
            format!(
                "AWS4-HMAC-SHA256 Credential={id}/{}, SignedHeaders={}, Signature={sig}",
                scope.path(),
                signed.join(";")
            ),
        );
    if form.is_some() {
        r = r.header(
            "content-type",
            "application/x-www-form-urlencoded; charset=utf-8",
        );
    }
    let r = r.body(body).send().await.map_err(|e| format!("{e:?}"))?;
    let status = r.status().as_u16();
    Ok((status, r.text().await.unwrap_or_default()))
}

async fn retry<T, F: std::future::Future<Output = Result<T, String>>>(f: impl Fn() -> F) -> T {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        match f().await {
            Ok(v) => return v,
            Err(e) if std::time::Instant::now() > deadline => panic!("{e}"),
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// The sandbox's dummy keys and an HTTPS client trusting its proxy's CA.
fn sandbox_keys(msb: &Path, ws: &dine_proto::WorkspaceId) -> ((String, String), reqwest::Client) {
    let fs = msb
        .join("vms")
        .join(ws.sandbox_name())
        .join("fs/home/dine/.aws");
    let creds = std::fs::read_to_string(fs.join("credentials")).unwrap();
    let field = |k: &str| {
        creds
            .lines()
            .skip_while(|l| l.trim() != "[default]")
            .find_map(|l| l.strip_prefix(&format!("{k} = ")))
            .unwrap_or_else(|| panic!("no {k} in {creds}"))
            .trim()
            .to_owned()
    };
    let ca = std::fs::read_to_string(fs.join("dine-ca.pem")).unwrap();
    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(ca.as_bytes()).unwrap()])
        .build()
        .unwrap();
    (
        (field("aws_access_key_id"), field("aws_secret_access_key")),
        client,
    )
}

/// Files under `dir` holding any of `needles`.
fn found_in(dir: &Path, needles: &[&str]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(b) = std::fs::read(&p) {
                let text = String::from_utf8_lossy(&b);
                for n in needles {
                    if text.contains(n) {
                        hits.push(format!("{} holds {n}", p.display()));
                    }
                }
            }
        }
    }
    hits
}

/// What every access-key sandbox must see, wherever it runs: IAM answers
/// (signed with the long-lived key, no session token), S3 still goes on
/// the session, a call that mints a credential is refused before AWS,
/// and the long-lived key is masked out of answers.
async fn reaches_every_api(host: &str, keys: (&str, &str), client: &reqwest::Client, seen: &Seen) {
    let list_users = "Action=ListUsers&Version=2010-05-08";
    let (status, body) =
        retry(|| call(client, host, keys, "iam", "us-east-1", Some(list_users))).await;
    assert_eq!(status, 200, "iam list-users: {body}");
    assert!(body.contains("alice"), "{body}");
    assert!(
        !body.contains(KEY_ID),
        "the long-lived key id reached the sandbox: {body}"
    );
    let (_, auth, token) = seen
        .lock()
        .unwrap()
        .iter()
        .rfind(|(s, ..)| s == "iam")
        .cloned()
        .unwrap();
    assert!(auth.contains(&format!("Credential={KEY_ID}/")), "{auth}");
    assert!(token.is_empty(), "IAM got a session token: {token}");

    let (status, body) = retry(|| call(client, host, keys, "s3", "eu-west-1", None)).await;
    assert_eq!(status, 200, "s3: {body}");
    let (_, auth, token) = seen.lock().unwrap().last().cloned().unwrap();
    assert!(
        auth.contains(&format!("Credential={SESSION_ID}/")),
        "s3 not on the session: {auth}"
    );
    assert_eq!(token, SESSION_TOKEN);

    let before = seen.lock().unwrap().len();
    let mint = "Action=CreateAccessKey&UserName=alice&Version=2010-05-08";
    let (status, body) = retry(|| call(client, host, keys, "iam", "us-east-1", Some(mint))).await;
    assert_eq!(status, 403, "{body}");
    assert!(body.contains("CreateAccessKey"), "{body}");
    assert_eq!(
        seen.lock().unwrap().len(),
        before,
        "CreateAccessKey reached AWS"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_access_key_account_reaches_iam_from_a_sandbox_on_the_control_plane() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let sts = fake_sts().await;
    let (aws, seen) = fake_aws(&pki).await;
    let w = World::start_with(env(&sts, &aws, &pki));
    w.add_credential();
    let at = map_aws_port(&w.msb);
    let add = w.d.run(
        &[
            "cloud",
            "add",
            "aws",
            "--access-key-id",
            KEY_ID,
            "--name",
            "aws-dev",
            "--region",
            "eu-west-1",
        ],
        &format!("{AWS_SECRET}\n"),
    );
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "aws-dev",
        "hi",
    ]);
    w.wait_running(&id).await;
    let (keys, client) = sandbox_keys(&w.msb, &id.workspace);
    let host = format!("127.0.0.1:{at}");
    reaches_every_api(&host, (&keys.0, &keys.1), &client, &seen).await;
    let hits = found_in(&w.msb, &[AWS_SECRET, SESSION_SECRET, SESSION_TOKEN]);
    assert!(hits.is_empty(), "{hits:#?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_access_key_account_reaches_iam_from_a_sandbox_on_a_worker() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let pki = Pki::new();
    let sts = fake_sts().await;
    let (aws, seen) = fake_aws(&pki).await;
    let f = fleet_env(env(&sts, &aws, &pki), |_| {}, |_| {});
    let at = map_aws_port(&f.worker.msb);
    f.cp.add_credential();
    let add = f.cp.d.run(
        &[
            "cloud",
            "add",
            "aws",
            "--access-key-id",
            KEY_ID,
            "--name",
            "aws-dev",
            "--region",
            "eu-west-1",
        ],
        &format!("{AWS_SECRET}\n"),
    );
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    let id = common::device::new_on_worker(
        &f,
        &[
            "--agent",
            "claude",
            "--cred",
            "anthropic",
            "--cred",
            "aws-dev",
            "hi",
        ],
    )
    .await;
    f.worker.wait_running(&id).await;
    let (keys, client) = sandbox_keys(&f.worker.msb, &id.workspace);
    let host = format!("127.0.0.1:{at}");
    reaches_every_api(&host, (&keys.0, &keys.1), &client, &seen).await;
    // The worker never had the long-lived key: not on its disk, not in its sandbox.
    let hits = found_in(&f.worker.msb, &[AWS_SECRET, SESSION_SECRET, SESSION_TOKEN]);
    assert!(hits.is_empty(), "{hits:#?}");
    let hits = found_in(&f.worker.d.home, &[AWS_SECRET]);
    assert!(hits.is_empty(), "{hits:#?}");
}
