//! AWS session credentials, made on the control plane from an account's
//! long-lived key: AssumeRole (with the account's external id and session
//! policy) when it names a role, else GetSessionToken. Workers and their
//! AWS proxies get only these, for an hour; the key stays on the control
//! plane, and nothing of either enters a sandbox. The calls AWS refuses to
//! GetSessionToken sessions (IAM, most of STS) the control plane signs
//! with the key itself (`aws_proxy::sign_with_key`).

use crate::aws_proxy::{Credentials, sigv4};
use crate::oauth::RefreshError;
use crate::vault::Minted;
use dine_proto::cloud::CloudSpec;

/// STS's global endpoint, which signs for us-east-1.
pub const STS: &str = "https://sts.amazonaws.com";
const DURATION_SECS: u64 = 3600;

/// Session credentials for `spec`, signed with `secret`, from [`STS`] (or
/// `DINE_AWS_STS_URL`, for tests).
pub async fn mint(
    http: &reqwest::Client,
    spec: &CloudSpec,
    secret: &str,
    now: u64,
) -> Result<Minted, RefreshError> {
    let url = std::env::var("DINE_AWS_STS_URL").unwrap_or_else(|_| STS.into());
    mint_at(http, &url, spec, secret, now).await
}

/// [`mint`] against the STS at `url`.
pub async fn mint_at(
    http: &reqwest::Client,
    url: &str,
    spec: &CloudSpec,
    secret: &str,
    now: u64,
) -> Result<Minted, RefreshError> {
    let CloudSpec::Aws {
        access_key_id,
        role_arn,
        external_id,
        session_policy,
        ..
    } = spec
    else {
        return Err(RefreshError::Refused("not an AWS account".into()));
    };
    let body = {
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("Version", "2011-06-15")
            .append_pair("DurationSeconds", &DURATION_SECS.to_string());
        match role_arn {
            Some(role) => {
                form.append_pair("Action", "AssumeRole")
                    .append_pair("RoleArn", role)
                    .append_pair("RoleSessionName", "dine");
                if let Some(e) = external_id {
                    form.append_pair("ExternalId", e);
                }
                if let Some(p) = session_policy {
                    form.append_pair("Policy", p);
                }
            }
            None => {
                form.append_pair("Action", "GetSessionToken");
            }
        }
        form.finish()
    };
    let parsed = reqwest::Url::parse(url).map_err(|e| RefreshError::Refused(e.to_string()))?;
    let host = match parsed.port() {
        Some(p) => format!("{}:{p}", parsed.host_str().unwrap_or_default()),
        None => parsed.host_str().unwrap_or_default().to_owned(),
    };
    let at = amz_date(now);
    let scope = sigv4::Scope {
        date: at[..8].to_owned(),
        region: "us-east-1".into(),
        service: "sts".into(),
    };
    let content_type = "application/x-www-form-urlencoded; charset=utf-8";
    let headers = vec![
        ("content-type".to_string(), content_type.to_string()),
        ("host".to_string(), host),
        ("x-amz-date".to_string(), at.clone()),
    ];
    let signed = ["content-type", "host", "x-amz-date"];
    let path = match parsed.path() {
        "" => "/",
        p => p,
    };
    let canon = sigv4::canonical_request(
        "POST",
        path,
        "",
        &headers,
        &signed,
        &sigv4::hex_sha256(body.as_bytes()),
        false,
    );
    let signature = sigv4::signature(secret, &scope, &sigv4::string_to_sign(&at, &scope, &canon));
    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key_id}/{}, SignedHeaders={}, Signature={signature}",
        scope.path(),
        signed.join(";")
    );
    let r = http
        .post(url)
        .header("content-type", content_type)
        .header("x-amz-date", &at)
        .header("authorization", authorization)
        .body(body)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| RefreshError::Failed(format!("asking AWS STS: {e}")))?;
    let status = r.status();
    let text = r
        .text()
        .await
        .map_err(|e| RefreshError::Failed(format!("reading AWS STS's answer: {e}")))?;
    if !status.is_success() {
        let why = tag(&text, "Message").unwrap_or_else(|| status.to_string());
        return Err(match status.as_u16() {
            400 | 401 | 403 => RefreshError::Refused(format!("AWS STS refused it: {why}")),
            _ => RefreshError::Failed(format!("AWS STS answered {status}: {why}")),
        });
    }
    let (Some(id), Some(key), Some(token), Some(exp)) = (
        tag(&text, "AccessKeyId"),
        tag(&text, "SecretAccessKey"),
        tag(&text, "SessionToken"),
        tag(&text, "Expiration"),
    ) else {
        return Err(RefreshError::Failed(
            "AWS STS's answer has no credentials".into(),
        ));
    };
    let expires = exp
        .parse::<jiff::Timestamp>()
        .map(|t| t.as_second().max(0) as u64)
        .unwrap_or(now + DURATION_SECS);
    let token = serde_json::json!({ "access_key_id": id, "secret_access_key": key, "session_token": token });
    Ok(Minted {
        key: "aws".into(),
        token: token.to_string(),
        expires,
        hosts: Vec::new(),
    })
}

/// Whether `spec` is an account added with only a long-lived access key
/// (no role, no Roles Anywhere): minted with GetSessionToken, whose
/// credentials AWS refuses for IAM and most of STS. Those calls are signed
/// with the key on the control plane instead (`aws_proxy::Relayed`).
pub fn is_access_key(spec: &CloudSpec) -> bool {
    matches!(
        spec,
        CloudSpec::Aws {
            role_arn: None,
            roles_anywhere: None,
            ..
        }
    )
}

/// The long-lived key of an access-key account (`is_access_key`), whose
/// secret is `secret`.
pub fn long_lived_key(spec: &CloudSpec, secret: &str) -> Option<Credentials> {
    match spec {
        CloudSpec::Aws { access_key_id, .. } if is_access_key(spec) && !secret.is_empty() => {
            Some(Credentials {
                access_key_id: access_key_id.clone(),
                secret_access_key: secret.to_owned(),
                session_token: None,
            })
        }
        _ => None,
    }
}

/// The session credentials in a minted AWS token.
pub fn session(m: &Minted) -> Option<Credentials> {
    let v: serde_json::Value = serde_json::from_str(&m.token).ok()?;
    Some(Credentials {
        access_key_id: v["access_key_id"].as_str()?.to_owned(),
        secret_access_key: v["secret_access_key"].as_str()?.to_owned(),
        session_token: v["session_token"].as_str().map(str::to_owned),
    })
}

/// `YYYYMMDDTHHMMSSZ` for Unix seconds `now`.
fn amz_date(now: u64) -> String {
    jiff::Timestamp::from_second(now as i64)
        .map(|t| t.strftime("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_default()
}

/// The text of the first `<name>` element: STS answers small, flat XML.
fn tag(xml: &str, name: &str) -> Option<String> {
    let start = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let end = start + xml[start..].find(&format!("</{name}>"))?;
    Some(xml[start..end].to_owned())
}

/// How long an EKS token is good for: EKS accepts a presigned URL for 15
/// minutes from its date.
pub const EKS_TOKEN_SECS: u64 = 14 * 60;

/// The token `aws eks get-token` prints for `cluster` in `region`:
/// `k8s-aws-v1.` and a presigned STS GetCallerIdentity URL that names the
/// cluster in a signed `x-k8s-aws-id` header. EKS asks STS who signed it.
pub fn eks_token(creds: &Credentials, cluster: &str, region: &str, now: u64) -> String {
    let host = format!("sts.{region}.amazonaws.com");
    let at = amz_date(now);
    let scope = sigv4::Scope {
        date: at[..8].to_owned(),
        region: region.to_owned(),
        service: "sts".into(),
    };
    let mut q = form_urlencoded::Serializer::new(String::new());
    q.append_pair("Action", "GetCallerIdentity")
        .append_pair("Version", "2011-06-15")
        .append_pair("X-Amz-Algorithm", "AWS4-HMAC-SHA256")
        .append_pair(
            "X-Amz-Credential",
            &format!("{}/{}", creds.access_key_id, scope.path()),
        )
        .append_pair("X-Amz-Date", &at)
        .append_pair("X-Amz-Expires", "60")
        .append_pair("X-Amz-SignedHeaders", "host;x-k8s-aws-id");
    if let Some(t) = &creds.session_token {
        q.append_pair("X-Amz-Security-Token", t);
    }
    let query = q.finish();
    let headers = vec![
        ("host".to_string(), host.clone()),
        ("x-k8s-aws-id".to_string(), cluster.to_owned()),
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
    let signature = sigv4::signature(
        &creds.secret_access_key,
        &scope,
        &sigv4::string_to_sign(&at, &scope, &canon),
    );
    let url = format!("https://{host}/?{query}&X-Amz-Signature={signature}");
    format!(
        "k8s-aws-v1.{}",
        data_encoding::BASE64URL_NOPAD.encode(url.as_bytes())
    )
}
