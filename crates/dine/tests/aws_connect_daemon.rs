//! Connect AWS in one click, with a real dined: Connect gives the
//! CloudFormation quick-create link with everything filled in, the stack's
//! reporter calls dine's public callback with the one-time code, and the
//! control plane checks a session with its certificate and keeps the
//! account. No download, no copy, no paste. Against stand-ins for S3 (the
//! hosted template) and IAM Roles Anywhere.

use crate::common;
use common::fake::World;
use common::pinned::{post, send};
use dine_proto::{Request, Response};
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const CREATED: &str = r#"{"credentialSet":[{"credentials":{"accessKeyId":"ASIAEXAMPLE","secretAccessKey":"session-secret-example","sessionToken":"session-token-example","expiration":"2099-01-01T00:00:00Z"}}]}"#;

/// An HTTP stand-in answering every request with `status` and `body`.
async fn serve(status: u16, body: String) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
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

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Setup {
    w: World,
    callback_port: u16,
    _callback: Callback,
}

/// `dine relay callback`, as dine-connect-callback.service runs it: a
/// process of its own, which dined neither starts nor serves.
struct Callback(std::process::Child);

impl Callback {
    async fn start(home: &std::path::Path, port: u16) -> Callback {
        let dir = home.join("data/connect-callback");
        let cb = Callback(
            std::process::Command::new(common::BIN)
                .args([
                    "relay",
                    "callback",
                    "--listen",
                    &format!("127.0.0.1:{port}"),
                    "--host",
                    "127.0.0.1",
                    "--dir",
                ])
                .arg(&dir)
                .env("DINE_HOME", home)
                .spawn()
                .unwrap(),
        );
        for _ in 0..200 {
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                return cb;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("dine relay callback never listened");
    }
}

impl Drop for Callback {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A dined that is both the control plane and the relay's host, with the
/// relay's callback process beside it, and Roles Anywhere answering `status`.
async fn setup(status: u16) -> Setup {
    let s = setup_unhosted(status).await;
    // The owner hosts dine's template once.
    let template = serve(200, dine::rolesanywhere::TEMPLATE.into()).await;
    match s
        .w
        .d
        .request(Request::AwsTemplateSet {
            url: format!("{template}/dine-aws.yaml"),
        })
        .await
    {
        Response::Ok => {}
        other => panic!("{other:?}\n{}", s.w.d.log()),
    }
    s
}

/// As `setup`, on a fleet that hosts no template.
async fn setup_unhosted(status: u16) -> Setup {
    let callback_port = free_port();
    let w = World::start_with(vec![
        (
            "DINE_AWS_ROLESANYWHERE_URL".into(),
            serve(status, CREATED.into()).await,
        ),
        (
            "DINE_CONNECT_CALLBACK_PORT".into(),
            callback_port.to_string(),
        ),
        ("DINE_CONNECT_CALLBACK_HOST".into(), "127.0.0.1".into()),
        // AWS may refuse a session for a while after the stack's role is
        // made; tests need not wait the real minute and a half.
        ("DINE_AWS_VERIFY_SECS".into(), "1".into()),
    ]);
    let callback = Callback::start(&w.d.home, callback_port).await;
    Setup {
        w,
        callback_port,
        _callback: callback,
    }
}

/// Connect AWS: the id to watch and the link's filled-in parameters.
async fn begin(w: &World) -> (String, HashMap<String, String>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        match w
            .d
            .request(Request::AwsConnectBegin {
                region: "eu-west-1".into(),
                policies: vec!["arn:aws:iam::aws:policy/ReadOnlyAccess".into()],
            })
            .await
        {
            Response::AwsConnectStart { id, url } => {
                let fragment = url.split_once('#').unwrap().1;
                let q = fragment
                    .strip_prefix("/stacks/quickcreate?")
                    .expect(fragment);
                return (
                    id,
                    form_urlencoded::parse(q.as_bytes()).into_owned().collect(),
                );
            }
            // The callback registers itself a moment after dined starts.
            Response::Error { message }
                if message.contains("callback") && std::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            other => panic!("{other:?}\n{}", w.d.log()),
        }
    }
}

fn report(code: &str) -> String {
    serde_json::json!({
        "code": code,
        "trust_anchor_arn": "arn:aws:rolesanywhere:eu-west-1:123456789012:trust-anchor/ta-1",
        "profile_arn": "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p-1",
        "role_arn": "arn:aws:iam::123456789012:role/dine-agents",
    })
    .to_string()
}

/// Asks until the connection is no longer waiting.
async fn settled(w: &World, id: &str) -> Response {
    for _ in 0..200 {
        let r =
            w.d.request(Request::AwsConnectStatus { id: id.into() })
                .await;
        match &r {
            Response::AwsConnectState { state, .. } if state == "waiting" => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            _ => return r,
        }
    }
    panic!("still waiting\n{}", w.d.log())
}

#[tokio::test]
async fn the_stack_reports_back_by_itself_and_the_account_connects() {
    let Setup {
        w,
        callback_port,
        _callback: _cb,
        ..
    } = setup(201).await;
    let (id, q) = begin(&w).await;
    assert_eq!(
        q["param_ManagedPolicyArns"],
        "arn:aws:iam::aws:policy/ReadOnlyAccess"
    );
    assert_eq!(
        q["param_CallbackUrl"],
        format!("https://127.0.0.1:{callback_port}/dine/aws-connect")
    );
    assert!(q["templateURL"].ends_with("/dine-aws.yaml"));
    assert!(q["stackName"].starts_with("dine-"));
    let code = q["param_ConnectCode"].clone();
    assert_eq!(code.len(), 43);
    match w
        .d
        .request(Request::AwsConnectStatus { id: id.clone() })
        .await
    {
        Response::AwsConnectState { state, .. } => assert_eq!(state, "waiting"),
        other => panic!("{other:?}"),
    }

    // The stack's reporter, pinned to the callback's certificate.
    let pin = &q["param_CallbackPin"];
    assert_eq!(
        send(
            callback_port,
            pin,
            post("/dine/aws-connect", &report(&code))
        )
        .await,
        Ok(202)
    );
    let info = match settled(&w, &id).await {
        Response::AwsConnectState {
            state,
            credential: Some(c),
            ..
        } if state == "connected" => c,
        other => panic!("{other:?}\n{}", w.d.log()),
    };
    assert_eq!(info.name, "aws-123456789012");
    let Some(dine_proto::cloud::CloudSpec::Aws {
        access_key_id,
        role_arn,
        roles_anywhere: Some(ra),
        ..
    }) = &info.cloud
    else {
        panic!("{info:?}")
    };
    assert!(access_key_id.is_empty(), "no access key exists");
    assert_eq!(
        role_arn.as_deref(),
        Some("arn:aws:iam::123456789012:role/dine-agents")
    );
    assert_eq!(
        ra.profile_arn,
        "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p-1"
    );
    let text = format!("{:?}", w.d.request(Request::CredList).await);
    assert!(!text.contains("session-secret-example") && !text.contains("PRIVATE KEY"));

    // The code worked once: the same report again is refused.
    assert_eq!(
        send(
            callback_port,
            pin,
            post("/dine/aws-connect", &report(&code))
        )
        .await,
        Ok(403)
    );
    // Nothing secret was logged.
    assert!(!w.d.log().contains(&code), "the code is never logged");
}

#[tokio::test]
async fn a_report_with_a_code_dine_did_not_issue_connects_nothing() {
    let Setup {
        w,
        callback_port,
        _callback: _cb,
        ..
    } = setup(201).await;
    let (id, q) = begin(&w).await;
    let made_up = "A".repeat(43);
    assert_eq!(
        send(
            callback_port,
            &q["param_CallbackPin"],
            post("/dine/aws-connect", &report(&made_up))
        )
        .await,
        Ok(403)
    );
    match w.d.request(Request::AwsConnectStatus { id }).await {
        Response::AwsConnectState { state, .. } => assert_eq!(state, "waiting"),
        other => panic!("{other:?}"),
    }
    assert!(!format!("{:?}", w.d.request(Request::CredList).await).contains("aws-123456789012"));
}

#[tokio::test]
async fn a_certificate_aws_refuses_shows_why_on_the_card() {
    let Setup {
        w,
        callback_port,
        _callback: _cb,
        ..
    } = setup(403).await;
    let (id, q) = begin(&w).await;
    assert_eq!(
        send(
            callback_port,
            &q["param_CallbackPin"],
            post("/dine/aws-connect", &report(&q["param_ConnectCode"]))
        )
        .await,
        Ok(202)
    );
    match settled(&w, &id).await {
        Response::AwsConnectState { state, message, .. } => {
            assert_eq!(state, "failed");
            assert!(message.unwrap_or_default().contains("refused"));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_hosted_template_that_is_not_dines_is_never_linked_to() {
    let w = World::start();
    let other = serve(
        200,
        "AWSTemplateFormatVersion: \"2010-09-09\"\nResources: {}\n".into(),
    )
    .await;
    match w
        .d
        .request(Request::AwsTemplateSet {
            url: format!("{other}/dine-aws.yaml"),
        })
        .await
    {
        Response::Error { message } => {
            assert!(message.contains("not dine's template"), "{message}")
        }
        other => panic!("{other:?}"),
    }
    match w
        .d
        .request(Request::AwsTemplateSet {
            url: "https://example.com/dine-aws.yaml".into(),
        })
        .await
    {
        Response::Error { message } => assert!(message.contains("S3"), "{message}"),
        other => panic!("{other:?}"),
    }
}

/// The whole click, as AWS would run it: the template's own reporter (its
/// Lambda code, run with Python) is the CloudFormation custom resource,
/// posting to the relay host's callback process.
#[tokio::test]
async fn the_templates_reporter_connects_the_account() {
    let python = std::env::var("DINE_TEST_PYTHON").unwrap_or_else(|_| "python3".into());
    let Setup {
        w, _callback: _cb, ..
    } = setup(201).await;
    let (id, q) = begin(&w).await;

    let doc = &yaml_rust2::YamlLoader::load_from_str(dine::rolesanywhere::TEMPLATE).unwrap()[0];
    let code = doc["Resources"]["Reporter"]["Properties"]["Code"]["ZipFile"]
        .as_str()
        .unwrap();
    let dir = std::env::temp_dir().join(format!("dine-e2e-reporter-{}", common::unique()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("reporter.py"), code).unwrap();
    let cfn = serve(200, String::new()).await;
    let event = serde_json::json!({
        "RequestType": "Create",
        "ResponseURL": format!("{cfn}/response"),
        "StackId": "arn:aws:cloudformation:eu-west-1:123456789012:stack/dine/1",
        "RequestId": "r-1",
        "LogicalResourceId": "Report",
        "ResourceProperties": {
            "ConnectCode": q["param_ConnectCode"],
            "CallbackUrl": q["param_CallbackUrl"],
            "CallbackPin": q["param_CallbackPin"],
            "TrustAnchorArn": "arn:aws:rolesanywhere:eu-west-1:123456789012:trust-anchor/ta-1",
            "ProfileArn": "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p-1",
            "RoleArn": "arn:aws:iam::123456789012:role/dine-agents",
        },
    })
    .to_string();
    let harness = format!(
        "import json, sys\nsys.path.insert(0, {:?})\nimport reporter\nreporter.handler(json.loads(sys.argv[1]), None)\n",
        dir.to_str().unwrap()
    );
    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(python)
            .args(["-I", "-c", &harness, &event])
            .output()
            .expect("this test needs Python 3: install python3 or set DINE_TEST_PYTHON")
    })
    .await
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    match settled(&w, &id).await {
        Response::AwsConnectState {
            state,
            credential: Some(c),
            ..
        } if state == "connected" => assert_eq!(c.name, "aws-123456789012"),
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

/// A stack that reports while dined is down is told it reached dine, and
/// the account connects once dined is back: the callback never waits for
/// dined, nor goes through it.
#[tokio::test]
async fn a_report_made_while_dined_is_down_connects_once_dined_is_back() {
    let Setup {
        mut w,
        callback_port,
        _callback: _cb,
        ..
    } = setup(201).await;
    let (id, q) = begin(&w).await;
    w.d.signal(rustix::process::Signal::TERM);
    assert_eq!(
        send(
            callback_port,
            &q["param_CallbackPin"],
            post("/dine/aws-connect", &report(&q["param_ConnectCode"]))
        )
        .await,
        Ok(202)
    );
    w.d.come_back();
    match settled(&w, &id).await {
        Response::AwsConnectState { state, .. } if state == "connected" => {}
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

/// The control plane restarting while it checks the stack's session with
/// AWS picks the check up again: the account still connects, and the
/// connection is never left checking forever.
#[tokio::test]
async fn a_control_plane_restart_during_the_aws_check_still_connects() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU16, Ordering};
    // Roles Anywhere refuses until the test says otherwise, as AWS does
    // while it comes to trust a new role.
    let status = Arc::new(AtomicU16::new(403));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ra = format!("http://{}", l.local_addr().unwrap());
    let st = status.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let st = st.load(Ordering::SeqCst);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let _ = s.read(&mut buf).await;
                let out = format!(
                    "HTTP/1.1 {st} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{CREATED}",
                    CREATED.len()
                );
                let _ = s.write_all(out.as_bytes()).await;
            });
        }
    });
    let callback_port = free_port();
    let mut w = World::start_with(vec![
        ("DINE_AWS_ROLESANYWHERE_URL".into(), ra),
        (
            "DINE_CONNECT_CALLBACK_PORT".into(),
            callback_port.to_string(),
        ),
        ("DINE_CONNECT_CALLBACK_HOST".into(), "127.0.0.1".into()),
        ("DINE_AWS_VERIFY_SECS".into(), "120".into()),
    ]);
    let _cb = Callback::start(&w.d.home, callback_port).await;
    let template = serve(200, dine::rolesanywhere::TEMPLATE.into()).await;
    assert!(matches!(
        w.d.request(Request::AwsTemplateSet {
            url: format!("{template}/dine-aws.yaml"),
        })
        .await,
        Response::Ok
    ));
    let (id, q) = begin(&w).await;
    assert_eq!(
        send(
            callback_port,
            &q["param_CallbackPin"],
            post("/dine/aws-connect", &report(&q["param_ConnectCode"]))
        )
        .await,
        Ok(202)
    );
    w.d.restart();
    status.store(201, Ordering::SeqCst);
    match settled(&w, &id).await {
        Response::AwsConnectState { state, .. } if state == "connected" => {}
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

/// A fleet that hosts no template: Connect AWS gives dine's template, this
/// connection's parameters as its defaults, to upload on the console's
/// Create stack page; the stack it makes reports back by itself.
#[tokio::test]
async fn with_no_hosted_template_the_console_upload_connects() {
    let Setup {
        w,
        callback_port,
        _callback: _cb,
    } = setup_unhosted(201).await;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    let (id, template, console_url) = loop {
        match w
            .d
            .request(Request::AwsConnectBegin {
                region: "eu-west-1".into(),
                policies: vec!["arn:aws:iam::aws:policy/ReadOnlyAccess".into()],
            })
            .await
        {
            Response::AwsConnectUpload {
                id,
                template,
                console_url,
            } => break (id, template, console_url),
            Response::Error { message }
                if message.contains("callback") && std::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            other => panic!("{other:?}\n{}", w.d.log()),
        }
    };
    assert_eq!(
        console_url,
        "https://eu-west-1.console.aws.amazon.com/cloudformation/home?region=eu-west-1#/stacks/create"
    );
    assert!(!template.contains("PRIVATE KEY"));
    let doc = &yaml_rust2::YamlLoader::load_from_str(&template).unwrap()[0];
    let dine_doc =
        &yaml_rust2::YamlLoader::load_from_str(dine::rolesanywhere::TEMPLATE).unwrap()[0];
    assert_eq!(
        doc["Resources"], dine_doc["Resources"],
        "only defaults are added"
    );
    let default = |p: &str| doc["Parameters"][p]["Default"].as_str().unwrap().to_owned();
    assert_eq!(
        default("ManagedPolicyArns"),
        "arn:aws:iam::aws:policy/ReadOnlyAccess"
    );
    assert_eq!(
        default("CallbackUrl"),
        format!("https://127.0.0.1:{callback_port}/dine/aws-connect")
    );
    assert!(default("CertificateCommonName").starts_with("dine-"));
    assert!(!default("CaCertificate").contains('\n'));
    let code = default("ConnectCode");
    assert_eq!(code.len(), 43);

    assert_eq!(
        send(
            callback_port,
            &default("CallbackPin"),
            post("/dine/aws-connect", &report(&code))
        )
        .await,
        Ok(202)
    );
    match settled(&w, &id).await {
        Response::AwsConnectState {
            state,
            credential: Some(c),
            ..
        } if state == "connected" => assert_eq!(c.name, "aws-123456789012"),
        other => panic!("{other:?}\n{}", w.d.log()),
    }
    assert!(!w.d.log().contains(&code), "the code is never logged");
}
