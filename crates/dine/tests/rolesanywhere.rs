//! AWS through IAM Roles Anywhere: the control plane makes its own CA and
//! certificate, and trades the certificate for session credentials with
//! CreateSession, against a stand-in that checks the request the way AWS
//! documents it ("Signing process for IAM Roles Anywhere"). No access key
//! exists, and nothing needs signing in again.

use dine::oauth::RefreshError;
use dine::rolesanywhere::{self, Session};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const NOW: u64 = 1_795_000_000;

/// A stand-in for rolesanywhere.{region}.amazonaws.com answering every
/// request with `status` and `body`; each request is recorded whole.
async fn endpoint(status: u16, body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let log = log.clone();
            tokio::spawn(async move {
                let mut req = Vec::new();
                let mut buf = vec![0u8; 16384];
                loop {
                    let n = s.read(&mut buf).await.unwrap();
                    req.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&req).to_string();
                    if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if rest.len() >= len || n == 0 {
                            log.lock().unwrap().push(text);
                            break;
                        }
                    }
                }
                let out = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
            });
        }
    });
    (url, seen)
}

const CREATED: &str = r#"{"credentialSet":[{"credentials":{"accessKeyId":"ASIAEXAMPLE","secretAccessKey":"session-secret-example","sessionToken":"session-token-example","expiration":"2026-11-26T13:00:00Z"},"roleArn":"arn:aws:iam::123456789012:role/dine"}],"subjectArn":"arn:aws:rolesanywhere:eu-west-1:123456789012:subject/s1"}"#;

fn session() -> Session {
    Session {
        region: "eu-west-1".into(),
        trust_anchor_arn: "arn:aws:rolesanywhere:eu-west-1:123456789012:trust-anchor/ta-1".into(),
        profile_arn: "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p-1".into(),
        role_arn: "arn:aws:iam::123456789012:role/dine".into(),
    }
}

fn header<'a>(req: &'a str, name: &str) -> &'a str {
    req.split("\r\n\r\n")
        .next()
        .unwrap()
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim())
        })
        .unwrap_or_else(|| panic!("no {name} header in {req}"))
}

#[tokio::test]
async fn a_certificate_from_dines_own_ca_is_traded_for_session_credentials() {
    let (url, seen) = endpoint(201, CREATED).await;
    let keys = rolesanywhere::Keys::new("dine-fleet", NOW).unwrap();
    let minted = rolesanywhere::mint_at(
        &dine::push::http_client().unwrap(),
        &url,
        &session(),
        &keys,
        NOW,
    )
    .await
    .unwrap();
    let creds = dine::aws_sts::session(&minted).expect("the AWS proxy reads it as any session");
    assert_eq!(creds.access_key_id, "ASIAEXAMPLE");
    assert_eq!(creds.secret_access_key, "session-secret-example");
    assert_eq!(
        creds.session_token.as_deref(),
        Some("session-token-example")
    );
    assert_eq!(
        minted.expires,
        "2026-11-26T13:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second() as u64
    );

    let req = seen.lock().unwrap()[0].clone();
    assert!(req.starts_with("POST /sessions "), "{req}");
    let body: serde_json::Value =
        serde_json::from_str(req.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(body["trustAnchorArn"], session().trust_anchor_arn);
    assert_eq!(body["profileArn"], session().profile_arn);
    assert_eq!(body["roleArn"], session().role_arn);
    assert_eq!(body["durationSeconds"], 3600);

    // The leaf goes in X-Amz-X509 as base64 DER; AWS checks it against the
    // trust anchor's CA, so it is the certificate dine keeps.
    let x509 = header(&req, "x-amz-x509");
    let der = data_encoding::BASE64.decode(x509.as_bytes()).unwrap();
    assert_eq!(der, keys.leaf_der());

    // "identical to SigV4, with the exception of the keys used, the
    // signature algorithm": recomputed here from AWS's description.
    let auth = header(&req, "authorization");
    let rest = auth
        .strip_prefix("AWS4-X509-ECDSA-SHA256 Credential=")
        .expect(auth);
    let (credential, rest) = rest.split_once(", SignedHeaders=").unwrap();
    let (signed, signature) = rest.split_once(", Signature=").unwrap();
    let (serial, scope) = credential.split_once('/').unwrap();
    assert_eq!(
        serial,
        keys.leaf_serial(),
        "the leaf's serial number in decimal"
    );
    assert!(serial.chars().all(|c| c.is_ascii_digit()));
    let at = header(&req, "x-amz-date");
    assert_eq!(
        scope,
        format!("{}/eu-west-1/rolesanywhere/aws4_request", &at[..8])
    );
    assert_eq!(signed, "content-type;host;x-amz-date;x-amz-x509");
    let body_text = req.split("\r\n\r\n").nth(1).unwrap();
    let canonical = format!(
        "POST\n/sessions\n\ncontent-type:{}\nhost:{}\nx-amz-date:{at}\nx-amz-x509:{x509}\n\n{signed}\n{}",
        header(&req, "content-type"),
        header(&req, "host"),
        data_encoding::HEXLOWER.encode(&Sha256::digest(body_text.as_bytes())),
    );
    let to_sign = format!(
        "AWS4-X509-ECDSA-SHA256\n{at}\n{scope}\n{}",
        data_encoding::HEXLOWER.encode(&Sha256::digest(canonical.as_bytes()))
    );
    let sig = data_encoding::HEXLOWER
        .decode(signature.as_bytes())
        .unwrap();
    ring::signature::UnparsedPublicKey::new(
        &ring::signature::ECDSA_P256_SHA256_ASN1,
        keys.leaf_public_key(),
    )
    .verify(to_sign.as_bytes(), &sig)
    .expect("signed with the leaf's key");
}

#[tokio::test]
async fn the_ca_and_leaf_are_what_aws_requires_and_last_years() {
    let keys = rolesanywhere::Keys::new("dine-fleet", NOW).unwrap();
    // The CA goes into the trust anchor; it is public.
    let ca = keys.ca_pem();
    assert!(ca.starts_with("-----BEGIN CERTIFICATE-----"), "{ca}");
    // Ten years: nothing to renew until then.
    assert!(
        keys.expires() >= NOW + 9 * 365 * 86400,
        "{}",
        keys.expires()
    );
    // The keys survive being stored and read back, one line, as the vault keeps secrets.
    let sealed = keys.to_value();
    assert!(!sealed.contains('\n'));
    let back = rolesanywhere::Keys::from_value(&sealed).unwrap();
    assert_eq!(back.leaf_der(), keys.leaf_der());
    assert_eq!(back.leaf_serial(), keys.leaf_serial());
    assert_eq!(back.common_name(), "dine-fleet");
}

#[tokio::test]
async fn a_refused_certificate_is_refused_and_aws_being_down_is_tried_again() {
    let keys = rolesanywhere::Keys::new("dine-fleet", NOW).unwrap();
    let http = dine::push::http_client().unwrap();
    let (url, _) = endpoint(403, r#"{"message":"Untrusted signing certificate"}"#).await;
    match rolesanywhere::mint_at(&http, &url, &session(), &keys, NOW).await {
        Err(RefreshError::Refused(why)) => assert!(why.contains("Untrusted"), "{why}"),
        other => panic!("{other:?}"),
    }
    let (url, _) = endpoint(503, r#"{"message":"busy"}"#).await;
    assert!(matches!(
        rolesanywhere::mint_at(&http, &url, &session(), &keys, NOW).await,
        Err(RefreshError::Failed(_))
    ));
}

#[test]
fn the_three_arns_the_stack_reports_must_be_one_accounts_and_one_regions() {
    let s = session();
    assert_eq!(
        Session::from_arns(&s.trust_anchor_arn, &s.profile_arn, &s.role_arn).unwrap(),
        s
    );
    assert!(Session::from_arns(&s.role_arn, &s.profile_arn, &s.trust_anchor_arn).is_err());
    let other_region = s.profile_arn.replace("eu-west-1", "us-east-1");
    assert!(Session::from_arns(&s.trust_anchor_arn, &other_region, &s.role_arn).is_err());
    let other_account = s.role_arn.replace("123456789012", "210987654321");
    assert!(Session::from_arns(&s.trust_anchor_arn, &s.profile_arn, &other_account).is_err());
}

/// The static template, as YAML.
fn template() -> yaml_rust2::Yaml {
    yaml_rust2::YamlLoader::load_from_str(rolesanywhere::TEMPLATE)
        .unwrap()
        .remove(0)
}

#[test]
fn one_static_template_trusts_only_dines_certificate_and_reports_back_by_itself() {
    let t = rolesanywhere::TEMPLATE;
    for want in [
        "AWS::RolesAnywhere::TrustAnchor",
        "CERTIFICATE_BUNDLE",
        "AWS::RolesAnywhere::Profile",
        "rolesanywhere.amazonaws.com",
        "sts:AssumeRole",
        "sts:TagSession",
        "sts:SetSourceIdentity",
        "aws:PrincipalTag/x509Subject/CN",
        "aws:SourceArn",
        "AWS::Lambda::Function",
    ] {
        assert!(t.contains(want), "{want} missing");
    }
    let doc = template();
    for p in [
        "CaCertificate",
        "CertificateCommonName",
        "ConnectCode",
        "CallbackUrl",
        "CallbackPin",
        "ManagedPolicyArns",
    ] {
        assert!(!doc["Parameters"][p].is_badvalue(), "parameter {p}");
    }
    // The custom resource hands the stack's own ARNs to dine's callback.
    let report = &doc["Resources"]["Report"]["Properties"];
    assert!(!report["ServiceToken"].is_badvalue());
    for p in [
        "ConnectCode",
        "CallbackUrl",
        "CallbackPin",
        "TrustAnchorArn",
        "ProfileArn",
        "RoleArn",
    ] {
        assert!(!report[p].is_badvalue(), "Report passes {p}");
    }
    let code = doc["Resources"]["Reporter"]["Properties"]["Code"]["ZipFile"]
        .as_str()
        .unwrap();
    assert!(
        code.contains("getpeercert"),
        "the reporter pins dine's certificate"
    );
}

#[test]
fn connect_aws_is_one_link_with_everything_filled_in() {
    let keys = rolesanywhere::Keys::new("dine-fleet", NOW).unwrap();
    let url = rolesanywhere::quick_create_url(&rolesanywhere::QuickCreate {
        template_url: "https://example-bucket.s3.eu-west-1.amazonaws.com/dine/roles-anywhere.yaml",
        region: "eu-west-1",
        stack: "dine-fleet",
        keys: &keys,
        code: "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU",
        callback_url: "https://relay.example.com/dine/aws-connect",
        callback_pin: &"ab".repeat(32),
        policies: &["arn:aws:iam::aws:policy/ReadOnlyAccess".to_owned()],
    });
    let (base, fragment) = url.split_once('#').unwrap();
    assert_eq!(
        base,
        "https://eu-west-1.console.aws.amazon.com/cloudformation/home?region=eu-west-1"
    );
    let query = fragment
        .strip_prefix("/stacks/quickcreate?")
        .expect(fragment);
    let q: std::collections::HashMap<String, String> = form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect();
    assert_eq!(
        q["templateURL"],
        "https://example-bucket.s3.eu-west-1.amazonaws.com/dine/roles-anywhere.yaml"
    );
    assert_eq!(q["stackName"], "dine-fleet");
    assert_eq!(q["param_CertificateCommonName"], "dine-fleet");
    assert_eq!(
        q["param_ConnectCode"],
        "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU"
    );
    assert_eq!(
        q["param_CallbackUrl"],
        "https://relay.example.com/dine/aws-connect"
    );
    assert_eq!(q["param_CallbackPin"], "ab".repeat(32));
    assert_eq!(
        q["param_ManagedPolicyArns"],
        "arn:aws:iam::aws:policy/ReadOnlyAccess"
    );
    // The CA on one line, as a console field holds it: its PEM lines joined by "|".
    let pem_body = keys
        .ca_pem()
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect::<Vec<_>>()
        .join("|");
    assert_eq!(q["param_CaCertificate"], pem_body);
    // The template reassembles it as PEM for the trust anchor.
    assert!(rolesanywhere::TEMPLATE.contains("-----BEGIN CERTIFICATE-----"));
}

/// Runs the template's own reporter (Python, as Lambda runs it) against
/// dine's real callback server and a stand-in for CloudFormation's response
/// URL: it must post the ARNs and code to the pinned callback and always
/// tell CloudFormation how it went, or the stack would hang for an hour.
#[tokio::test]
async fn the_reporter_posts_to_the_pinned_callback_and_always_answers_cloudformation() {
    let python = std::env::var("DINE_TEST_PYTHON").unwrap_or_else(|_| "python3".into());
    assert!(
        std::process::Command::new(&python)
            .arg("--version")
            .output()
            .is_ok(),
        "this test needs Python 3: install python3 or set DINE_TEST_PYTHON"
    );
    let code = template()["Resources"]["Reporter"]["Properties"]["Code"]["ZipFile"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = std::env::temp_dir().join(format!("dine-reporter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("reporter.py"), &code).unwrap();

    // dine's callback, as the relay host's callback process serves it.
    let tls = dine::connect_callback::CallbackTls::load_or_make(
        &sealed_for(std::path::Path::new(&dir.join("tls"))),
        &dir.join("tls"),
        "localhost",
    )
    .unwrap();
    let pin = tls.pin().to_owned();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let got: Arc<Mutex<Vec<dine::connect_callback::Callback>>> = Arc::default();
    let g = got.clone();
    tokio::spawn(dine::connect_callback::serve(
        l,
        tls,
        Default::default(),
        Arc::new(move |c| {
            g.lock().unwrap().push(c);
            Box::pin(async { Ok(()) })
        }),
    ));
    // CloudFormation's presigned response URL.
    let (cfn, answers) = endpoint(200, "").await;

    let run = |pin: &str| {
        let event = serde_json::json!({
            "RequestType": "Create",
            "ResponseURL": format!("{cfn}/response"),
            "StackId": "arn:aws:cloudformation:eu-west-1:123456789012:stack/dine/1",
            "RequestId": "r-1",
            "LogicalResourceId": "Report",
            "ResourceProperties": {
                "ConnectCode": "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU",
                "CallbackUrl": format!("https://127.0.0.1:{port}/dine/aws-connect"),
                "CallbackPin": pin,
                "TrustAnchorArn": session().trust_anchor_arn,
                "ProfileArn": session().profile_arn,
                "RoleArn": session().role_arn,
            },
        });
        let harness = format!(
            "import json, sys\nsys.path.insert(0, {dir:?})\nimport reporter\nreporter.handler(json.loads(sys.argv[1]), None)\n",
            dir = dir.to_str().unwrap()
        );
        let python = python.clone();
        let event = event.to_string();
        tokio::task::spawn_blocking(move || {
            std::process::Command::new(python)
                .args(["-I", "-c", &harness, &event])
                .output()
                .unwrap()
        })
    };
    let out = run(&pin).await.unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    {
        let got = got.lock().unwrap();
        assert_eq!(got.len(), 1, "the callback got the stack's report");
        assert_eq!(got[0].role_arn, session().role_arn);
        assert_eq!(got[0].code, "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU");
    }
    let answer = answers.lock().unwrap()[0].clone();
    assert!(answer.starts_with("PUT /response "), "{answer}");
    assert!(answer.contains(r#""Status": "SUCCESS""#), "{answer}");

    // A certificate that is not the pinned one: nothing is sent, and the
    // stack is told it failed, so it rolls back rather than hang.
    let out = run(&"0".repeat(64)).await.unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(got.lock().unwrap().len(), 1);
    let answer = answers.lock().unwrap()[1].clone();
    assert!(answer.contains(r#""Status": "FAILED""#), "{answer}");
}

/// A callback that is busy for a moment (429, 5xx, a dropped connection)
/// gets the report again: the reporter tries for half a minute, then tells
/// CloudFormation how it went, never letting the stack hang.
#[tokio::test]
async fn the_reporter_tries_again_while_the_callback_is_busy() {
    let python = std::env::var("DINE_TEST_PYTHON").unwrap_or_else(|_| "python3".into());
    let code = template()["Resources"]["Reporter"]["Properties"]["Code"]["ZipFile"]
        .as_str()
        .unwrap()
        .to_owned();
    let dir = std::env::temp_dir().join(format!("dine-reporter-busy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("reporter.py"), &code).unwrap();
    // A callback answering 503, then 429, then 202.
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = rcgen::CertificateParams::new(vec!["localhost".into()])
        .unwrap()
        .self_signed(&key)
        .unwrap();
    let pin = data_encoding::HEXLOWER.encode(&Sha256::digest(cert.der()));
    let cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(
        vec![cert.der().clone()],
        rustls::pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into()),
    )
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let calls = Arc::new(Mutex::new(0u32));
    let c2 = calls.clone();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = l.accept().await.unwrap();
            let (acceptor, calls) = (acceptor.clone(), c2.clone());
            tokio::spawn(async move {
                let Ok(mut t) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = vec![0u8; 8192];
                let _ = t.read(&mut buf).await;
                let n = {
                    let mut c = calls.lock().unwrap();
                    *c += 1;
                    *c
                };
                let status = match n {
                    1 => "503 Service Unavailable",
                    2 => "429 Too Many Requests",
                    _ => "202 Accepted",
                };
                let _ = t
                    .write_all(
                        format!(
                            "HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await;
                let _ = t.shutdown().await;
            });
        }
    });
    let (cfn, answers) = endpoint(200, "").await;
    let event = serde_json::json!({
        "RequestType": "Create",
        "ResponseURL": format!("{cfn}/response"),
        "StackId": "arn:aws:cloudformation:eu-west-1:123456789012:stack/dine/1",
        "RequestId": "r-1",
        "LogicalResourceId": "Report",
        "ResourceProperties": {
            "ConnectCode": "dGhlLW9uZS10aW1lLWNvZGUtZm9yLXRoaXMtY29ubmU",
            "CallbackUrl": format!("https://127.0.0.1:{port}/dine/aws-connect"),
            "CallbackPin": pin,
            "TrustAnchorArn": session().trust_anchor_arn,
            "ProfileArn": session().profile_arn,
            "RoleArn": session().role_arn,
        },
    })
    .to_string();
    let harness = format!(
        "import json, sys\nsys.path.insert(0, {dir:?})\nimport reporter\nreporter.handler(json.loads(sys.argv[1]), None)\n",
        dir = dir.to_str().unwrap()
    );
    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(python)
            .args(["-I", "-c", &harness, &event])
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(*calls.lock().unwrap(), 3);
    let answer = answers
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.starts_with("PUT /response "))
        .cloned()
        .unwrap_or_default();
    assert!(answer.contains(r#""Status": "SUCCESS""#), "{answer}");
    // The code is a stack parameter no one reading the stack sees.
    assert_eq!(
        template()["Parameters"]["ConnectCode"]["NoEcho"].as_bool(),
        Some(true)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Sealed files for a test's own directory, with a key beside it.
fn sealed_for(dir: &std::path::Path) -> dine::state::Sealed {
    dine::state::Sealed::with_key_file(&dir.with_extension("key"), dir).unwrap()
}
