//! The control plane trades an AWS account's long-lived key for session
//! credentials: AssumeRole (with its external id and session policy) when
//! the account names a role, else GetSessionToken. The request is SigV4
//! signed with the real key, checked here by a fake STS.

use dine::aws_proxy::sigv4;
use dine_proto::cloud::CloudSpec;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use std::sync::{Arc, Mutex};

const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

/// A fake STS on loopback: checks the signature with `SECRET`, keeps each
/// form it got, answers session credentials (or 403 for a bad signature).
async fn fake_sts() -> (String, Arc<Mutex<Vec<String>>>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let s = seen.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let s = s.clone();
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(move |req: Request<Incoming>| {
                    let s = s.clone();
                    async move {
                        let (parts, body) = req.into_parts();
                        let body = body.collect().await.unwrap().to_bytes();
                        let form = String::from_utf8(body.to_vec()).unwrap();
                        let headers: Vec<(String, String)> = parts
                            .headers
                            .iter()
                            .map(|(k, v)| (k.to_string(), v.to_str().unwrap().to_owned()))
                            .collect();
                        let auth = sigv4::parse_authorization(
                            parts.headers["authorization"].to_str().unwrap(),
                        )
                        .unwrap();
                        let signed: Vec<&str> = auth.signed.iter().map(String::as_str).collect();
                        let canon = sigv4::canonical_request(
                            "POST",
                            parts.uri.path(),
                            parts.uri.query().unwrap_or(""),
                            &headers,
                            &signed,
                            &sigv4::hex_sha256(&body),
                            false,
                        );
                        let at = parts.headers["x-amz-date"].to_str().unwrap();
                        let want = sigv4::signature(
                            SECRET,
                            &auth.scope,
                            &sigv4::string_to_sign(at, &auth.scope, &canon),
                        );
                        let ok = want == auth.signature
                            && auth.access_key_id == "AKIAIOSFODNN7EXAMPLE"
                            && auth.scope.service == "sts";
                        s.lock().unwrap().push(form);
                        let (status, xml) = if ok {
                            (
                                200,
                                "<AssumeRoleResponse><AssumeRoleResult><Credentials><AccessKeyId>ASIASESSIONKEYEXAMPLE</AccessKeyId><SecretAccessKey>session/secret/EXAMPLE</SecretAccessKey><SessionToken>FwoGZXIvYXdzEXAMPLETOKEN</SessionToken><Expiration>2040-01-01T00:00:00Z</Expiration></Credentials></AssumeRoleResult></AssumeRoleResponse>",
                            )
                        } else {
                            (
                                403,
                                "<ErrorResponse><Error><Code>SignatureDoesNotMatch</Code><Message>The request signature we calculated does not match</Message></Error></ErrorResponse>",
                            )
                        };
                        Ok::<_, std::convert::Infallible>(
                            Response::builder()
                                .status(status)
                                .body(Full::new(Bytes::from(xml)))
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

fn spec(role: Option<&str>) -> CloudSpec {
    CloudSpec::Aws {
        access_key_id: "AKIAIOSFODNN7EXAMPLE".into(),
        role_arn: role.map(str::to_owned),
        external_id: role.map(|_| "ext-123".into()),
        session_policy: role.map(|_| r#"{"Version":"2012-10-17","Statement":[]}"#.into()),
        services: vec![],
        regions: vec![],
        actions: Vec::new(),
        roles_anywhere: None,
    }
}

#[tokio::test]
async fn a_role_is_assumed_with_its_external_id_and_session_policy() {
    let (url, seen) = fake_sts().await;
    let http = dine::push::http_client().unwrap();
    let m = dine::aws_sts::mint_at(
        &http,
        &url,
        &spec(Some("arn:aws:iam::123456789012:role/agents")),
        SECRET,
        1_800_000_000,
    )
    .await
    .unwrap();
    assert_eq!(m.key, "aws");
    assert!(
        m.hosts.is_empty(),
        "AWS tokens go to dined's proxy, not msb"
    );
    let c = dine::aws_sts::session(&m).unwrap();
    assert_eq!(c.access_key_id, "ASIASESSIONKEYEXAMPLE");
    assert_eq!(c.secret_access_key, "session/secret/EXAMPLE");
    assert_eq!(c.session_token.as_deref(), Some("FwoGZXIvYXdzEXAMPLETOKEN"));
    assert_eq!(m.expires, 2_208_988_800);
    let form = seen.lock().unwrap()[0].clone();
    for part in [
        "Action=AssumeRole",
        "RoleArn=arn%3Aaws%3Aiam%3A%3A123456789012%3Arole%2Fagents",
        "ExternalId=ext-123",
        "Policy=",
        "DurationSeconds=3600",
    ] {
        assert!(form.contains(part), "{part} not in {form}");
    }
    assert!(!form.contains(SECRET));
}

#[tokio::test]
async fn without_a_role_the_key_gets_a_session_token_and_a_wrong_key_is_refused() {
    let (url, seen) = fake_sts().await;
    let http = dine::push::http_client().unwrap();
    dine::aws_sts::mint_at(&http, &url, &spec(None), SECRET, 1_800_000_000)
        .await
        .unwrap();
    assert!(seen.lock().unwrap()[0].contains("Action=GetSessionToken"));
    let e = dine::aws_sts::mint_at(&http, &url, &spec(None), "wrong", 1_800_000_000)
        .await
        .unwrap_err();
    assert!(
        matches!(&e, dine::oauth::RefreshError::Refused(w) if w.contains("does not match")),
        "{e:?}"
    );
}

// An EKS token is what `aws eks get-token` prints: k8s-aws-v1. and a
// presigned STS GetCallerIdentity URL naming the cluster, signed with the
// session credentials, which an EKS cluster checks with STS itself.
#[test]
fn an_eks_token_is_a_presigned_get_caller_identity_for_the_cluster() {
    let creds = dine::aws_proxy::Credentials {
        access_key_id: "ASIASESSIONEXAMPLE".into(),
        secret_access_key: "session/secret/EXAMPLE".into(),
        session_token: Some("SESSIONTOKEN".into()),
    };
    let t = dine::aws_sts::eks_token(&creds, "prod", "eu-west-1", 1_800_000_000);
    let b64 = t.strip_prefix("k8s-aws-v1.").expect("the token's prefix");
    let url = String::from_utf8(
        data_encoding::BASE64URL_NOPAD
            .decode(b64.as_bytes())
            .unwrap(),
    )
    .unwrap();
    let u = reqwest::Url::parse(&url).unwrap();
    assert_eq!(u.host_str(), Some("sts.eu-west-1.amazonaws.com"));
    let q: std::collections::HashMap<String, String> = u.query_pairs().into_owned().collect();
    assert_eq!(q["Action"], "GetCallerIdentity");
    assert_eq!(q["X-Amz-SignedHeaders"], "host;x-k8s-aws-id");
    assert_eq!(q["X-Amz-Security-Token"], "SESSIONTOKEN");
    assert!(
        q["X-Amz-Credential"].starts_with("ASIASESSIONEXAMPLE/20270115/eu-west-1/sts/aws4_request")
    );
    // The signature checks out with the session secret.
    let query: String = u
        .query()
        .unwrap()
        .split('&')
        .filter(|p| !p.starts_with("X-Amz-Signature="))
        .collect::<Vec<_>>()
        .join("&");
    let scope = sigv4::Scope {
        date: "20270115".into(),
        region: "eu-west-1".into(),
        service: "sts".into(),
    };
    let headers = vec![
        (
            "host".to_string(),
            "sts.eu-west-1.amazonaws.com".to_string(),
        ),
        ("x-k8s-aws-id".to_string(), "prod".to_string()),
    ];
    let canon = sigv4::canonical_request(
        "GET",
        "/",
        &query,
        &headers,
        &["host", "x-k8s-aws-id"],
        "UNSIGNED-PAYLOAD",
        false,
    );
    let want = sigv4::signature(
        "session/secret/EXAMPLE",
        &scope,
        &sigv4::string_to_sign(&q["X-Amz-Date"], &scope, &canon),
    );
    assert_eq!(q["X-Amz-Signature"], want);
    assert!(!url.contains("session/secret/EXAMPLE"));
}
