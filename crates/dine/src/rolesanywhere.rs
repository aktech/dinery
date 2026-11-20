//! AWS through IAM Roles Anywhere: no access key at all. The control plane
//! makes its own CA and a certificate it issued, keeps the certificate's
//! key sealed, and trades the certificate for an hour of session
//! credentials with CreateSession whenever they are due. AWS trusts the CA
//! through a trust anchor the owner's CloudFormation stack makes
//! ([`template`]). Both certificates last ten years, so nothing asks to be
//! signed in again for that long.
//!
//! AWS's docs: "Signing process for IAM Roles Anywhere", "CreateSession"
//! and "IAM Roles Anywhere trust model". No AWS SDK signs CreateSession.

use crate::aws_proxy::sigv4;
use crate::oauth::RefreshError;
use crate::vault::Minted;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use serde::{Deserialize, Serialize};

/// How long the CA and its certificate last.
const YEARS: i16 = 10;
/// How long each session is asked for: the role's default maximum.
const SESSION_SECS: u64 = 3600;
const ALGORITHM: &str = "AWS4-X509-ECDSA-SHA256";

/// What CreateSession names: the stack's trust anchor, profile and role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub region: String,
    pub trust_anchor_arn: String,
    pub profile_arn: String,
    pub role_arn: String,
}

impl Session {
    /// The trust anchor, profile and role a stack reports. They must be a
    /// trust anchor, a profile and a role of one account, the first two in
    /// one region.
    pub fn from_arns(trust_anchor: &str, profile: &str, role: &str) -> Result<Session, String> {
        // arn:aws:rolesanywhere:REGION:ACCOUNT:trust-anchor/ID
        let fields = |arn: &str| -> Option<(String, String, String, String)> {
            let p: Vec<&str> = arn.splitn(6, ':').collect();
            (p.len() == 6 && p[0] == "arn" && !arn.contains(char::is_whitespace)).then(|| {
                (
                    p[2].to_owned(),
                    p[3].to_owned(),
                    p[4].to_owned(),
                    p[5].to_owned(),
                )
            })
        };
        let bad = || {
            "the stack reported ARNs that are not a trust anchor, a profile and a role of one account, the first two in one region"
                .to_owned()
        };
        let (Some(t), Some(p), Some(r)) = (fields(trust_anchor), fields(profile), fields(role))
        else {
            return Err(bad());
        };
        let ok = t.0 == "rolesanywhere"
            && t.3.starts_with("trust-anchor/")
            && p.0 == "rolesanywhere"
            && p.3.starts_with("profile/")
            && r.0 == "iam"
            && r.3.starts_with("role/")
            && !t.1.is_empty()
            && t.1 == p.1
            && t.2 == p.2
            && t.2 == r.2
            && t.1
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err(bad());
        }
        Ok(Session {
            region: t.1,
            trust_anchor_arn: trust_anchor.to_owned(),
            profile_arn: profile.to_owned(),
            role_arn: role.to_owned(),
        })
    }
}

/// dine's CA and the certificate it issued, with that certificate's key.
/// The CA's own key is dropped once the certificate is made: nothing else
/// is ever issued from it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Keys {
    cn: String,
    ca_pem: String,
    leaf_der: String,
    /// PKCS#8, base64. Never leaves the control plane.
    leaf_key: String,
    serial: String,
    expires: u64,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keys")
            .field("cn", &self.cn)
            .field("serial", &self.serial)
            .field("expires", &self.expires)
            .finish_non_exhaustive()
    }
}

/// A big-endian unsigned number in decimal, as AWS names a serial number.
fn decimal(bytes: &[u8]) -> String {
    let mut digits: Vec<u8> = vec![0];
    for b in bytes {
        let mut carry = *b as u32;
        for d in digits.iter_mut() {
            let v = *d as u32 * 256 + carry;
            *d = (v % 10) as u8;
            carry = v / 10;
        }
        while carry > 0 {
            digits.push((carry % 10) as u8);
            carry /= 10;
        }
    }
    while digits.len() > 1 && digits.last() == Some(&0) {
        digits.pop();
    }
    digits.iter().rev().map(|d| char::from(b'0' + d)).collect()
}

fn ymd(t: jiff::Timestamp) -> (i32, u8, u8) {
    let d = t.to_zoned(jiff::tz::TimeZone::UTC).date();
    (d.year() as i32, d.month() as u8, d.day() as u8)
}

impl Keys {
    /// A new CA and a certificate for `cn` (the role's trust policy names
    /// it), both valid from a day before `now` for ten years.
    pub fn new(cn: &str, now: u64) -> anyhow::Result<Keys> {
        let start = jiff::Timestamp::from_second(now as i64 - 86400)?;
        let end = start
            .to_zoned(jiff::tz::TimeZone::UTC)
            .checked_add(jiff::Span::new().years(YEARS))?
            .timestamp();
        let (sy, sm, sd) = ymd(start);
        let (ey, em, ed) = ymd(end);
        let ca_key = KeyPair::generate()?;
        let mut ca = CertificateParams::new(Vec::<String>::new())?;
        ca.distinguished_name
            .push(rcgen::DnType::CommonName, format!("{cn} CA"));
        ca.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        ca.not_before = rcgen::date_time_ymd(sy, sm, sd);
        ca.not_after = rcgen::date_time_ymd(ey, em, ed);
        let ca_cert = ca.self_signed(&ca_key)?;
        let issuer = Issuer::new(ca, ca_key);

        let key = KeyPair::generate()?;
        let mut serial = [0u8; 16];
        getrandom::fill(&mut serial).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
        serial[0] &= 0x7f;
        serial[0] |= 0x01;
        let mut leaf = CertificateParams::new(Vec::<String>::new())?;
        leaf.distinguished_name.push(rcgen::DnType::CommonName, cn);
        leaf.is_ca = IsCa::ExplicitNoCa;
        leaf.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        leaf.serial_number = Some(rcgen::SerialNumber::from_slice(&serial));
        leaf.not_before = rcgen::date_time_ymd(sy, sm, sd);
        leaf.not_after = rcgen::date_time_ymd(ey, em, ed);
        let cert = leaf.signed_by(&key, &issuer)?;
        let b64 = |b: &[u8]| data_encoding::BASE64.encode(b);
        Ok(Keys {
            cn: cn.to_owned(),
            ca_pem: crate::service_tls::pem("CERTIFICATE", ca_cert.der()),
            leaf_der: b64(cert.der()),
            leaf_key: b64(&key.serialize_der()),
            serial: decimal(&serial),
            expires: end.as_second() as u64,
        })
    }

    /// The CA, PEM: the trust anchor's certificate. Public.
    pub fn ca_pem(&self) -> &str {
        &self.ca_pem
    }

    pub fn common_name(&self) -> &str {
        &self.cn
    }

    /// When the certificates end, Unix seconds.
    pub fn expires(&self) -> u64 {
        self.expires
    }

    pub fn leaf_der(&self) -> Vec<u8> {
        data_encoding::BASE64
            .decode(self.leaf_der.as_bytes())
            .unwrap_or_default()
    }

    /// The certificate's serial number in decimal.
    pub fn leaf_serial(&self) -> &str {
        &self.serial
    }

    fn signer(&self) -> Result<ring::signature::EcdsaKeyPair, String> {
        let der = data_encoding::BASE64
            .decode(self.leaf_key.as_bytes())
            .map_err(|_| "the certificate's key is unreadable".to_owned())?;
        ring::signature::EcdsaKeyPair::from_pkcs8(
            &ring::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            &der,
            &ring::rand::SystemRandom::new(),
        )
        .map_err(|_| "the certificate's key is unusable".to_owned())
    }

    /// The certificate's public key, as an uncompressed P-256 point.
    pub fn leaf_public_key(&self) -> Vec<u8> {
        use ring::signature::KeyPair as _;
        self.signer()
            .map(|k| k.public_key().as_ref().to_vec())
            .unwrap_or_default()
    }

    /// One line, as the vault keeps a secret.
    pub fn to_value(&self) -> String {
        data_encoding::BASE64.encode(serde_json::to_string(self).unwrap_or_default().as_bytes())
    }

    pub fn from_value(v: &str) -> Result<Keys, String> {
        data_encoding::BASE64
            .decode(v.as_bytes())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| "the stored certificate is unreadable".to_owned())
    }
}

/// Session credentials for `s` from CreateSession at
/// `https://rolesanywhere.{region}.amazonaws.com`, or
/// `DINE_AWS_ROLESANYWHERE_URL` (tests).
pub async fn mint(
    http: &reqwest::Client,
    s: &Session,
    keys: &Keys,
    now: u64,
) -> Result<Minted, RefreshError> {
    let url = std::env::var("DINE_AWS_ROLESANYWHERE_URL")
        .unwrap_or_else(|_| format!("https://rolesanywhere.{}.amazonaws.com", s.region));
    mint_at(http, &url, s, keys, now).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    credential_set: Vec<CredentialSet>,
}

#[derive(Deserialize)]
struct CredentialSet {
    credentials: SessionCredentials,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionCredentials {
    access_key_id: String,
    secret_access_key: String,
    session_token: String,
    expiration: String,
}

/// [`mint`] against the endpoint at `base`. Nothing secret is in an error.
pub async fn mint_at(
    http: &reqwest::Client,
    base: &str,
    s: &Session,
    keys: &Keys,
    now: u64,
) -> Result<Minted, RefreshError> {
    let refused = RefreshError::Refused;
    let signer = keys.signer().map_err(refused)?;
    let url = format!("{}/sessions", base.trim_end_matches('/'));
    let parsed = reqwest::Url::parse(&url).map_err(|e| RefreshError::Refused(e.to_string()))?;
    let host = match parsed.port() {
        Some(p) => format!("{}:{p}", parsed.host_str().unwrap_or_default()),
        None => parsed.host_str().unwrap_or_default().to_owned(),
    };
    let body = serde_json::json!({
        "trustAnchorArn": s.trust_anchor_arn,
        "profileArn": s.profile_arn,
        "roleArn": s.role_arn,
        "durationSeconds": SESSION_SECS,
    })
    .to_string();
    let at = jiff::Timestamp::from_second(now as i64)
        .map(|t| t.strftime("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_default();
    let scope = sigv4::Scope {
        date: at[..8].to_owned(),
        region: s.region.clone(),
        service: "rolesanywhere".into(),
    };
    let x509 = keys.leaf_der.clone();
    let content_type = "application/json";
    let headers = vec![
        ("content-type".to_string(), content_type.to_string()),
        ("host".to_string(), host),
        ("x-amz-date".to_string(), at.clone()),
        ("x-amz-x509".to_string(), x509.clone()),
    ];
    let signed = ["content-type", "host", "x-amz-date", "x-amz-x509"];
    let canon = sigv4::canonical_request(
        "POST",
        "/sessions",
        "",
        &headers,
        &signed,
        &sigv4::hex_sha256(body.as_bytes()),
        false,
    );
    let to_sign = format!(
        "{ALGORITHM}\n{at}\n{}\n{}",
        scope.path(),
        sigv4::hex_sha256(canon.as_bytes())
    );
    let sig = signer
        .sign(&ring::rand::SystemRandom::new(), to_sign.as_bytes())
        .map_err(|_| RefreshError::Failed("could not sign the session request".into()))?;
    let authorization = format!(
        "{ALGORITHM} Credential={}/{}, SignedHeaders={}, Signature={}",
        keys.serial,
        scope.path(),
        signed.join(";"),
        data_encoding::HEXLOWER.encode(sig.as_ref())
    );
    let r = http
        .post(&url)
        .header("content-type", content_type)
        .header("x-amz-date", &at)
        .header("x-amz-x509", &x509)
        .header("authorization", authorization)
        .body(body)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| RefreshError::Failed("AWS Roles Anywhere could not be reached".into()))?;
    let status = r.status().as_u16();
    let bytes = crate::avatar::capped(r, 64 * 1024)
        .await
        .ok_or_else(|| RefreshError::Failed("AWS's answer was cut off".into()))?;
    if !(200..300).contains(&status) {
        #[derive(Deserialize)]
        struct Error {
            message: Option<String>,
        }
        let why = serde_json::from_slice::<Error>(&bytes)
            .ok()
            .and_then(|e| e.message)
            .filter(|m| m.len() <= 300 && !m.contains(['\n', '\r']))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(match status {
            400 | 401 | 403 => {
                RefreshError::Refused(format!("AWS Roles Anywhere refused the certificate: {why}"))
            }
            _ => RefreshError::Failed(format!("AWS Roles Anywhere answered {why}")),
        });
    }
    let c: Created = serde_json::from_slice(&bytes)
        .map_err(|_| RefreshError::Failed("AWS's answer held no credentials".into()))?;
    let creds = c
        .credential_set
        .into_iter()
        .next()
        .ok_or_else(|| RefreshError::Failed("AWS's answer held no credentials".into()))?
        .credentials;
    let expires = creds
        .expiration
        .parse::<jiff::Timestamp>()
        .map(|t| t.as_second().max(0) as u64)
        .unwrap_or(now + SESSION_SECS);
    let token = serde_json::json!({
        "access_key_id": creds.access_key_id,
        "secret_access_key": creds.secret_access_key,
        "session_token": creds.session_token,
    });
    Ok(Minted {
        key: "aws".into(),
        token: token.to_string(),
        expires,
        hosts: Vec::new(),
    })
}

/// The one CloudFormation template every Connect AWS uses, the same for
/// everyone: what differs (dine's CA, the code, the callback) are its
/// parameters. It must be hosted in S3 for a quick-create link
/// (`AwsTemplateSet` checks the hosted copy is exactly this).
pub const TEMPLATE: &str = include_str!("rolesanywhere/dine-aws.yaml");

/// What a quick-create link fills in.
pub struct QuickCreate<'a> {
    /// Where [`TEMPLATE`] is hosted, in S3.
    pub template_url: &'a str,
    pub region: &'a str,
    pub stack: &'a str,
    pub keys: &'a Keys,
    /// The one-time code the stack reports back with.
    pub code: &'a str,
    pub callback_url: &'a str,
    /// The callback certificate's SHA-256, hex.
    pub callback_pin: &'a str,
    /// Managed policy ARNs for the role.
    pub policies: &'a [String],
}

impl QuickCreate<'_> {
    /// [`TEMPLATE`]'s parameters, as this connection fills them in.
    fn parameters(&self) -> [(&'static str, String); 6] {
        let ca = self
            .keys
            .ca_pem
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .collect::<Vec<_>>()
            .join("|");
        [
            ("CaCertificate", ca),
            ("CertificateCommonName", self.keys.cn.clone()),
            ("ConnectCode", self.code.to_owned()),
            ("CallbackUrl", self.callback_url.to_owned()),
            ("CallbackPin", self.callback_pin.to_owned()),
            ("ManagedPolicyArns", self.policies.join(",")),
        ]
    }
}

/// The CloudFormation console's quick-create page for [`TEMPLATE`] with
/// every parameter filled in: the owner signs in, ticks AWS's IAM
/// acknowledgement and creates the stack.
pub fn quick_create_url(q: &QuickCreate<'_>) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("templateURL", q.template_url)
        .append_pair("stackName", q.stack);
    for (name, value) in q.parameters() {
        query.append_pair(&format!("param_{name}"), &value);
    }
    format!(
        "https://{r}.console.aws.amazon.com/cloudformation/home?region={r}#/stacks/quickcreate?{}",
        query.finish(),
        r = q.region
    )
}

/// [`TEMPLATE`] with this connection's parameters as their defaults, for
/// the console's Create stack page, which takes an uploaded file but fills
/// in no parameters from a link. `q.template_url` is not used.
pub fn upload_template(q: &QuickCreate<'_>) -> String {
    let values = q.parameters();
    let mut out = String::with_capacity(TEMPLATE.len() + 4096);
    let (mut in_parameters, mut name) = (false, None::<&str>);
    for line in TEMPLATE.lines() {
        out.push_str(line);
        out.push('\n');
        if !line.starts_with(' ') {
            in_parameters = line == "Parameters:";
            name = None;
        } else if in_parameters && !line.starts_with("   ") {
            name = line.trim().strip_suffix(':');
        } else if let Some(n) = name
            && line.trim_start().starts_with("Type:")
            && let Some((_, v)) = values.iter().find(|(p, _)| *p == n)
        {
            out.push_str(&format!("    Default: '{}'\n", v.replace('\'', "''")));
        }
    }
    out
}

/// The CloudFormation console's Create stack page, where the owner
/// uploads [`upload_template`]'s file.
pub fn create_stack_url(region: &str) -> String {
    format!(
        "https://{region}.console.aws.amazon.com/cloudformation/home?region={region}#/stacks/create"
    )
}
