//! Cloud accounts: AWS, GCP and Azure credentials kept on the control
//! plane. A sandbox granted one gets only placeholders; dined signs its
//! requests (AWS) or mints the short-lived tokens its egress proxy swaps in
//! (GCP, Azure), so nothing credential-like enters the sandbox.

use serde::{Deserialize, Serialize};

/// What a cloud account holds besides its secret: readable by clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "snake_case")]
pub enum CloudSpec {
    /// The secret is the access key's secret.
    Aws {
        access_key_id: String,
        /// The role dined assumes for short-lived credentials, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role_arn: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        external_id: Option<String>,
        /// A session policy narrowing the role, JSON.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_policy: Option<String>,
        /// The only services agents may call ("s3", "ec2"); empty: any.
        #[serde(default)]
        services: Vec<String>,
        /// The only regions; empty: any.
        #[serde(default)]
        regions: Vec<String>,
        /// The only actions, `service:Action` with `*` (`s3:Get*`); empty: any.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        actions: Vec<String>,
        /// Set when dine reaches the account through IAM Roles Anywhere:
        /// the secret is then dine's certificate and its key, and
        /// `access_key_id` is empty. `role_arn` is the stack's role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        roles_anywhere: Option<RolesAnywhere>,
    },
    /// The secret is the service account's JSON key, or, with
    /// `federation`, the control plane's own signing key, which the
    /// project's workload identity pool trusts (no Google key exists).
    Gcp {
        project_id: String,
        client_email: String,
        /// OAuth scopes of the tokens dined mints; empty: cloud-platform.
        #[serde(default)]
        scopes: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        federation: Option<GcpFederation>,
    },
    /// The secret is the service principal's client secret.
    Azure {
        tenant_id: String,
        client_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subscription_id: Option<String>,
        /// The resources agents may get tokens for; empty: Azure Resource Manager only.
        #[serde(default)]
        resources: Vec<String>,
        /// Set when Connect Azure made the account: dine reaches it as the
        /// owner's Entra app `client_id` with dine's own certificate, and
        /// the secret is the certificate's key.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connect: Option<AzureConnect>,
    },
}

/// How Connect Azure reaches an account: the owner's Entra app, its
/// service principal in the account's tenant, and the roles dine gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureConnect {
    /// dine's id for the owner's app (`AzureAppInfo::id`).
    pub app: String,
    /// The app's service principal in the tenant (its object id).
    pub principal_id: String,
    /// The role assignments dine made, which stay in Azure until removed.
    #[serde(default)]
    pub assignments: Vec<AzureAssignment>,
    /// When dine's certificate ends, Unix seconds.
    pub expires: u64,
}

/// One role assignment Connect Azure made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureAssignment {
    /// Its Resource Manager id (`<scope>/providers/Microsoft.Authorization/roleAssignments/<guid>`).
    pub id: String,
    /// Where it applies: `/subscriptions/<id>` or `/subscriptions/<id>/resourceGroups/<name>`.
    pub scope: String,
    /// The role's name, e.g. Reader.
    pub role: String,
}

/// One of the owner's Entra apps that Connect Azure goes through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureAppInfo {
    pub id: String,
    pub label: String,
    pub client_id: String,
    pub redirect_uri: String,
    /// dine's certificate for the app, PEM: public, added to the app once.
    pub cert_pem: String,
    /// Its SHA-1 thumbprint, as the Azure portal shows it.
    pub thumbprint: String,
    /// When it ends, Unix seconds.
    pub expires: u64,
    /// The accounts connected through it.
    #[serde(default)]
    pub accounts: Vec<String>,
}

/// A subscription the person who signed in may see, and its resource groups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureSubscription {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub groups: Vec<String>,
}

/// A role Connect Azure offers, by its preset key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AzureRole {
    pub key: String,
    /// Azure's name for it, e.g. Reader.
    pub name: String,
    /// What it lets agents do, in words.
    pub detail: String,
    /// The resources agents need tokens for to use it.
    #[serde(default)]
    pub resources: Vec<String>,
}

/// Whether `s` is a GUID, as Azure writes ids.
pub fn guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

/// Whether `s` is a subscription or resource group scope:
/// `/subscriptions/<guid>` or `/subscriptions/<guid>/resourceGroups/<name>`.
pub fn azure_scope(s: &str) -> bool {
    let p: Vec<&str> = s.split('/').collect();
    let rg = |n: &str| {
        !n.is_empty()
            && n.len() <= 90
            && !n.ends_with('.')
            && n.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '(' | ')'))
    };
    match p.as_slice() {
        ["", "subscriptions", sub] => guid(sub),
        ["", "subscriptions", sub, "resourceGroups", name] => guid(sub) && rg(name),
        _ => false,
    }
}

/// Where an AWS account's IAM Roles Anywhere session comes from: the
/// owner's stack's trust anchor and profile, and when dine's certificate ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolesAnywhere {
    pub region: String,
    pub trust_anchor_arn: String,
    pub profile_arn: String,
    /// Unix seconds.
    pub expires: u64,
}

/// How dine reaches a GCP project with no key: a workload identity pool's
/// OIDC provider trusts dine's signing key, and only `subject` may
/// impersonate the service account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GcpFederation {
    pub project_number: String,
    pub pool: String,
    pub provider: String,
    /// The `iss` of dine's tokens, as the provider names it. Google never
    /// fetches it: the provider holds dine's public key itself.
    pub issuer: String,
    /// The `sub` of dine's tokens.
    pub subject: String,
    /// The roles dine granted the service account on the project, which
    /// stay there until removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    /// The runtime service account dine let it act as (Cloud Run), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub act_as: Option<String>,
}

impl GcpFederation {
    /// The provider's full name: what dine's tokens are addressed to.
    pub fn audience(&self) -> String {
        format!(
            "//iam.googleapis.com/projects/{}/locations/global/workloadIdentityPools/{}/providers/{}",
            self.project_number, self.pool, self.provider
        )
    }

    /// The one identity of the pool that may impersonate the service account.
    pub fn principal(&self) -> String {
        format!(
            "principal://iam.googleapis.com/projects/{}/locations/global/workloadIdentityPools/{}/subject/{}",
            self.project_number, self.pool, self.subject
        )
    }

    fn problem(&self) -> Option<String> {
        // Pool and provider ids: 4 to 32 lowercase letters, digits and -.
        let id = |s: &str| {
            (4..=32).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if self.project_number.is_empty()
            || self.project_number.len() > 20
            || !self.project_number.bytes().all(|b| b.is_ascii_digit())
        {
            return Some("the project number is not digits".into());
        }
        if !id(&self.pool) || !id(&self.provider) {
            return Some("the pool or provider id is not 4 to 32 of a-z, 0-9 and -".into());
        }
        let issuer_ok = self.issuer.strip_prefix("https://").is_some_and(|rest| {
            !rest.is_empty()
                && self.issuer.len() <= 200
                && !self.issuer.contains(char::is_whitespace)
        });
        if !issuer_ok {
            return Some("the issuer is not an https URL".into());
        }
        let sub_ok = !self.subject.is_empty()
            && self.subject.len() <= 127
            && self
                .subject
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b));
        (!sub_ok).then(|| "the subject is not a short word".into())
    }
}

impl CloudSpec {
    pub fn provider(&self) -> &'static str {
        match self {
            CloudSpec::Aws { .. } => "aws",
            CloudSpec::Gcp { .. } => "gcp",
            CloudSpec::Azure { .. } => "azure",
        }
    }

    /// The account in words: the AWS account, GCP project, Azure
    /// subscription. `None` for an AWS key without a role, whose account
    /// only AWS knows: the key id is never shown in its place.
    pub fn account(&self) -> Option<String> {
        match self {
            CloudSpec::Aws { role_arn, .. } => {
                role_arn.as_deref().and_then(arn_account).map(str::to_owned)
            }
            CloudSpec::Gcp { project_id, .. } => Some(project_id.clone()),
            CloudSpec::Azure {
                subscription_id,
                tenant_id,
                ..
            } => Some(subscription_id.clone().unwrap_or_else(|| tenant_id.clone())),
        }
    }

    /// What is wrong with it, if anything.
    pub fn problem(&self) -> Option<String> {
        let word = |s: &str| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        match self {
            CloudSpec::Aws {
                access_key_id,
                role_arn,
                external_id,
                session_policy,
                services,
                regions,
                actions,
                roles_anywhere,
            } => {
                let action_ok = |a: &str| {
                    a.split_once(':').is_some_and(|(svc, name)| {
                        word(svc)
                            && !name.is_empty()
                            && name.len() <= 128
                            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'*')
                    })
                };
                if let Some(bad) = actions.iter().find(|a| !action_ok(a)) {
                    return Some(format!(
                        "{bad:?} is not an action such as s3:GetObject or s3:Get*"
                    ));
                }
                let key_ok = (16..=128).contains(&access_key_id.len())
                    && access_key_id.bytes().all(|b| b.is_ascii_alphanumeric());
                if roles_anywhere.is_some() {
                    if !access_key_id.is_empty() || role_arn.is_none() {
                        return Some(
                            "an IAM Roles Anywhere account has a role and no access key".into(),
                        );
                    }
                } else if !key_ok {
                    return Some(format!(
                        "the access key id ending {} is not an AWS access key id",
                        crate::masked(access_key_id)
                    ));
                }
                if let Some(r) = role_arn
                    && (arn_account(r).is_none()
                        || !r.contains(":role/")
                        || r.contains(char::is_whitespace))
                {
                    return Some(format!(
                        "{r:?} is not a role ARN (arn:aws:iam::123456789012:role/name)"
                    ));
                }
                if external_id
                    .as_ref()
                    .is_some_and(|e| e.is_empty() || e.len() > 1224)
                {
                    return Some("the external id is empty or too long".into());
                }
                if session_policy.as_ref().is_some_and(|p| {
                    p.len() > 2048 || serde_json::from_str::<serde_json::Value>(p).is_err()
                }) {
                    return Some(
                        "the session policy is not JSON of at most 2048 characters".into(),
                    );
                }
                if let Some(s) = services.iter().chain(regions).find(|s| !word(s)) {
                    return Some(format!("{s:?} is not a service or region name"));
                }
                None
            }
            CloudSpec::Gcp {
                project_id,
                client_email,
                scopes,
                federation,
            } => {
                if let Some(why) = federation.as_ref().and_then(GcpFederation::problem) {
                    return Some(why);
                }
                if !word(project_id) {
                    return Some(format!("{project_id:?} is not a project id"));
                }
                if !client_email.ends_with(".gserviceaccount.com")
                    || client_email.contains(char::is_whitespace)
                {
                    return Some(format!("{client_email:?} is not a service account"));
                }
                scopes
                    .iter()
                    .find(|s| !s.starts_with("https://www.googleapis.com/auth/"))
                    .map(|s| format!("{s:?} is not a Google OAuth scope"))
            }
            CloudSpec::Azure {
                tenant_id,
                client_id,
                subscription_id,
                resources,
                connect,
            } => {
                if let Some(c) = connect {
                    if !guid(&c.principal_id) {
                        return Some("the service principal id is not an Azure id (a GUID)".into());
                    }
                    if let Some(a) = c.assignments.iter().find(|a| {
                        !azure_scope(&a.scope)
                            || a.id
                                .strip_prefix(&a.scope)
                                .and_then(|r| {
                                    r.strip_prefix(
                                        "/providers/Microsoft.Authorization/roleAssignments/",
                                    )
                                })
                                .is_none_or(|g| !guid(g))
                    }) {
                        return Some(format!(
                            "{:?} is not a role assignment of {:?}",
                            a.id, a.scope
                        ));
                    }
                }
                if let Some((what, _)) = [
                    ("tenant", Some(tenant_id)),
                    ("client", Some(client_id)),
                    ("subscription", subscription_id.as_ref()),
                ]
                .into_iter()
                .find(|(_, s)| s.is_some_and(|s| !guid(s)))
                {
                    return Some(format!("the {what} id is not an Azure id (a GUID)"));
                }
                resources
                    .iter()
                    .find(|r| !r.starts_with("https://") || r.contains(char::is_whitespace))
                    .map(|r| format!("{r:?} is not an Azure resource address"))
            }
        }
    }
}

/// The account in an ARN (`arn:aws:iam::123456789012:role/x`).
pub fn arn_account(arn: &str) -> Option<&str> {
    let account = arn.strip_prefix("arn:")?.split(':').nth(3)?;
    (account.len() == 12 && account.bytes().all(|b| b.is_ascii_digit())).then_some(account)
}
