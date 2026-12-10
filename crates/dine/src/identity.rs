//! Whose account a stored credential is. dined asks the service with the
//! real value, on the host; only the answer (a username, an email, a
//! picture) goes to the app, never the value.

use crate::avatar::{Pictures, capped};
use crate::vault::Credential;
use dine_proto::{CredIdentity, IdentityKind, IdentityStatus};
use serde::Deserialize;

/// The largest account answer read.
const MAX_ANSWER: usize = 64 * 1024;

/// Asks GitHub and Anthropic whose a credential is.
pub struct Checker {
    http: reqwest::Client,
    github: crate::github_api::Client,
    anthropic: String,
    pictures: Pictures,
}

/// What a check got back from a service.
enum Asked {
    Ok(reqwest::Response),
    /// The service refused the value.
    Refused,
    Failed(String),
}

impl Checker {
    pub fn new(http: reqwest::Client, github: crate::github_api::Client) -> Checker {
        Checker::with_bases(
            http,
            github,
            "https://avatars.githubusercontent.com",
            "https://api.anthropic.com",
        )
    }

    pub fn with_bases(
        http: reqwest::Client,
        github: crate::github_api::Client,
        avatars: &str,
        anthropic: &str,
    ) -> Checker {
        Checker {
            pictures: Pictures::with_bases(http.clone(), github.clone(), avatars),
            http,
            github,
            anthropic: anthropic.trim_end_matches('/').to_owned(),
        }
    }

    /// Whose `c` is, checked now (`now` in Unix seconds).
    pub async fn check(&self, c: &Credential, now: u64) -> CredIdentity {
        let mut id = CredIdentity {
            kind: kind_of(c),
            checked: now,
            ending: ending(&c.value),
            ..Default::default()
        };
        match id.kind {
            IdentityKind::Github => self.github(&c.name, &c.value, &mut id).await,
            IdentityKind::AnthropicKey => self.anthropic_key(&c.value, &mut id).await,
            IdentityKind::Claude => self.claude_token(&c.value, &mut id).await,
            IdentityKind::Key => {}
        }
        id
    }

    /// `GET /user`, with the ETag of the last answer: an unchanged account
    /// answers 304, which costs nothing of the token's limit.
    async fn github(&self, cred: &str, token: &str, id: &mut CredIdentity) {
        #[derive(Deserialize)]
        struct User {
            login: String,
            id: u64,
            #[serde(default)]
            name: Option<String>,
        }
        let r = self
            .github
            .get_cached(
                crate::github_api::Source::Identity,
                cred,
                Some(token),
                "/user",
                std::time::Duration::ZERO,
            )
            .await;
        let r = match r {
            Ok(r) if r.status == 200 => r,
            Ok(r) if r.status == 401 => {
                return refused(
                    id,
                    "GitHub refused the token: it is wrong, revoked or expired",
                );
            }
            Ok(r) if r.local => {
                return failed(
                    id,
                    "not asked: the token's hourly GitHub limit is used up".into(),
                );
            }
            Ok(r) => {
                return failed(
                    id,
                    format!("GitHub did not answer: it answered {}", r.status),
                );
            }
            Err(_) => return failed(id, "GitHub did not answer: it could not be reached".into()),
        };
        id.scopes = r.scopes.clone();
        id.expires = r.expires.clone();
        let Ok(user) = serde_json::from_str::<User>(&r.body) else {
            return failed(id, "GitHub's answer was not an account".into());
        };
        id.status = IdentityStatus::Ok;
        id.avatar = self.pictures.of_account(user.id).await;
        id.login = Some(user.login);
        id.name = user.name.filter(|n| !n.trim().is_empty());
    }
}

impl Checker {
    /// An Anthropic API key: `GET /v1/organizations/me` names the
    /// organization the key belongs to. No endpoint names a person for a key.
    async fn anthropic_key(&self, key: &str, id: &mut CredIdentity) {
        #[derive(Deserialize)]
        struct Org {
            name: Option<String>,
        }
        let r = self
            .http
            .get(format!("{}/v1/organizations/me", self.anthropic))
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .header("user-agent", "dine");
        let r = match ask(r).await {
            Asked::Ok(r) => r,
            Asked::Refused => {
                return refused(
                    id,
                    "Anthropic refused the key: it is wrong, revoked or disabled",
                );
            }
            Asked::Failed(e) => {
                return failed(id, format!("Anthropic did not say whose it is: {e}"));
            }
        };
        let Some(o) = json::<Org>(r).await else {
            return failed(id, "Anthropic's answer was not an organization".into());
        };
        id.status = IdentityStatus::Ok;
        id.org = some(o.name);
    }

    /// A `claude setup-token` token: whether Anthropic takes it, from
    /// `GET /v1/models` with OAuth (no model call, nothing spent). Its
    /// `user:inference` scope names no account (see `IdentityKind::Claude`).
    async fn claude_token(&self, token: &str, id: &mut CredIdentity) {
        let r = self
            .http
            .get(format!("{}/v1/models", self.anthropic))
            .bearer_auth(token)
            .header("anthropic-version", "2023-06-01")
            .header("anthropic-beta", "oauth-2025-04-20")
            .header("user-agent", "dine");
        match ask(r).await {
            Asked::Ok(_) => id.status = IdentityStatus::Ok,
            Asked::Refused => refused(
                id,
                "Anthropic refused the token: it is wrong, revoked or expired; make a new one with claude setup-token",
            ),
            Asked::Failed(e) => failed(id, format!("Anthropic did not say if it works: {e}")),
        }
    }
}

/// How `c` is checked: by where its value may go and what it looks like.
pub fn kind_of(c: &Credential) -> IdentityKind {
    let goes = |h: &str| c.hosts.iter().any(|x| x == h);
    if goes("api.github.com") {
        IdentityKind::Github
    } else if goes("api.anthropic.com") {
        // `claude setup-token` gives an OAuth token; the Console, API keys.
        if c.env == "CLAUDE_CODE_OAUTH_TOKEN" || c.value.starts_with("sk-ant-oat") {
            IdentityKind::Claude
        } else {
            IdentityKind::AnthropicKey
        }
    } else {
        IdentityKind::Key
    }
}

/// A non-empty string, trimmed.
fn some(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// The last four characters, for a value long enough that they say little.
fn ending(value: &str) -> Option<String> {
    let chars: Vec<char> = value.trim().chars().collect();
    (chars.len() >= 12).then(|| chars[chars.len() - 4..].iter().collect())
}

async fn ask(r: reqwest::RequestBuilder) -> Asked {
    match r.send().await {
        Ok(r) if r.status().is_success() => Asked::Ok(r),
        Ok(r) if r.status().as_u16() == 401 => Asked::Refused,
        Ok(r) => Asked::Failed(format!("it answered {}", r.status().as_u16())),
        Err(e) => Asked::Failed(if e.is_timeout() {
            "it took too long".into()
        } else {
            "it could not be reached".into()
        }),
    }
}

async fn json<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> Option<T> {
    serde_json::from_slice(&capped(r, MAX_ANSWER).await?).ok()
}

fn refused(id: &mut CredIdentity, why: &str) {
    id.status = IdentityStatus::Invalid;
    id.error = Some(why.into());
}

fn failed(id: &mut CredIdentity, why: String) {
    id.status = IdentityStatus::Error;
    id.error = Some(why);
}

/// `now`, with what it could not find out taken from `before`: a check
/// that got no answer, or a refused token, still shows whose it was.
pub fn merged(before: Option<&CredIdentity>, now: CredIdentity) -> CredIdentity {
    match before {
        Some(b) if now.status != IdentityStatus::Ok && b.kind == now.kind => CredIdentity {
            login: now.login.or_else(|| b.login.clone()),
            name: now.name.or_else(|| b.name.clone()),
            email: now.email.or_else(|| b.email.clone()),
            avatar: now.avatar.or_else(|| b.avatar.clone()),
            org: now.org.or_else(|| b.org.clone()),
            ..now
        },
        _ => now,
    }
}

/// Whose a credential is, in a few characters, for `dine cred ls`.
pub fn account(id: Option<&CredIdentity>) -> String {
    let Some(i) = id else {
        return "-".into();
    };
    let word = if i.kind == IdentityKind::Claude {
        "token"
    } else {
        "key"
    };
    let ending = i.ending.as_ref().map(|e| format!("{word} …{e}"));
    let who = match i.kind {
        IdentityKind::Github => i.login.as_ref().map(|l| format!("@{l}")),
        IdentityKind::AnthropicKey => i.org.clone(),
        IdentityKind::Claude | IdentityKind::Key => None,
    };
    let out = match (who, ending) {
        (Some(w), Some(e)) if i.kind == IdentityKind::AnthropicKey => format!("{w}, {e}"),
        (Some(w), _) => w,
        (None, Some(e)) => e,
        (None, None) => "-".into(),
    };
    match i.status {
        IdentityStatus::Invalid => out + " INVALID",
        IdentityStatus::Error => out + " (unchecked: no answer)",
        _ => out,
    }
}

/// What `dine cred ls` and `dine workflows ls` call a credential: its
/// connection's label, else its service and account, else the name its
/// person gave it. A generated id is never the name.
pub fn label(c: &dine_proto::CredentialInfo) -> String {
    if let Some(l) = &c.label {
        return l.clone();
    }
    if let Some(conn) = &c.connection {
        return conn.label.clone();
    }
    if c.cloud.is_some() {
        return c.name.clone();
    }
    if let Some(k) = &c.ssh {
        return match k.label.trim() {
            "" => format!("SSH key {}", c.name),
            l => format!("SSH key {l}"),
        };
    }
    if let Some(k) = &c.kube {
        return format!("Kubernetes {}", k.context);
    }
    if let Some(d) = &c.db {
        return format!("Postgres {} on {}", d.database, d.host);
    }
    if let Some(p) = &c.plugin {
        return match p.fields.get("host") {
            Some(h) => format!("{} on {h} (plug-in)", p.plugin),
            None => format!("{} (plug-in)", p.plugin),
        };
    }
    let service = match c.identity.as_ref().map(|i| i.kind) {
        Some(IdentityKind::Github) => "GitHub",
        Some(IdentityKind::Claude) => "Claude",
        Some(IdentityKind::AnthropicKey) => "Anthropic API",
        Some(IdentityKind::Key) => c.name.as_str(),
        None if c.oauth.is_some() => return "Google sign-in".into(),
        None => return c.name.clone(),
    };
    match account(c.identity.as_ref()) {
        a if a == "-" => service.to_owned(),
        a => format!("{service} {a}"),
    }
}

/// [`label`], then its tags: `acme-dev [work, finance]`.
pub fn tagged(c: &dine_proto::CredentialInfo) -> String {
    match c.tags.is_empty() {
        true => label(c),
        false => format!("{} [{}]", label(c), c.tags.join(", ")),
    }
}
