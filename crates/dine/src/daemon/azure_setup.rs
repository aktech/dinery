//! Set up Azure once, from the app, with no command line: the fleet's
//! Entra app is made by dined during one Microsoft sign-in.
//!
//! dine has no app of its own in Entra before this, so the sign-in goes
//! through Microsoft's public "Microsoft Graph Command Line Tools" client
//! (what `Connect-MgGraph` uses) with the device code flow (RFC 8628): it
//! needs no redirect address of dine's. dined asks for one delegated Graph
//! permission, shown before the person signs in: `AppRegistration.Create`,
//! Graph's least privileged permission for making an app (delegated
//! `Application.ReadWrite.OwnedBy` does not exist: it is an application
//! permission only), or `Application.ReadWrite.All` for a directory that
//! refuses the first. No refresh token is asked for.
//!
//! Once the person signs in, dined makes dine's certificate, asks Graph
//! for a multi-tenant app whose web redirect is the dine app's callback and
//! whose only credential is that certificate (its public half; no secret),
//! keeps it exactly as `dine connect azure-app add` does, and drops the
//! Graph token. The device code and the token are held only by the task
//! that polls, in memory.

use super::aws_connect::random_b64;
use super::azure_connect::{app_args, arm_error, claims, fleet_owner, new_app_key, tenant_ok};
use super::{Daemon, now};
use crate::authz::Principal;
use dine_proto::Response;
use std::sync::{Arc, LazyLock, Mutex};

/// Microsoft Graph Command Line Tools: Microsoft's public client for
/// signing in to Graph from a tool, with any Graph permission consented.
pub(super) const GRAPH_CLI: &str = "14d82eec-204b-4c2f-b7e8-296a70dab67e";
/// The most time a setup is followed, whatever Microsoft says.
const MAX_SECS: u64 = 15 * 60;
const MAX_SETUPS: usize = 8;

/// The permission `permission` names, as a scope; the only two asked for.
fn scope_of(permission: &str) -> anyhow::Result<&'static str> {
    match permission {
        "create" => Ok("https://graph.microsoft.com/AppRegistration.Create"),
        "all" => Ok("https://graph.microsoft.com/Application.ReadWrite.All"),
        other => anyhow::bail!(
            "{other:?} is not a permission Set up Azure asks for: create (AppRegistration.Create) or all (Application.ReadWrite.All)"
        ),
    }
}

/// Microsoft Graph, or a stand-in's (`DINE_AZURE_GRAPH`, tests).
fn graph() -> String {
    std::env::var("DINE_AZURE_GRAPH")
        .unwrap_or_else(|_| "https://graph.microsoft.com".into())
        .trim_end_matches('/')
        .to_owned()
}

enum Stage {
    Waiting,
    /// The app's client id, the directory it was made in, who signed in.
    Done(String, String, Option<String>),
    Cancelled,
    Failed(String),
}

struct Setup {
    id: String,
    by: Principal,
    started: u64,
    stage: Stage,
    /// Stops the task that follows the sign-in.
    task: Option<tokio::task::AbortHandle>,
}

/// Whether setup `id` is still wanted: not cancelled, and still listed.
fn wanted(id: &str) -> bool {
    SETUPS
        .lock()
        .unwrap()
        .iter()
        .any(|s| s.id == id && matches!(s.stage, Stage::Waiting))
}

static SETUPS: LazyLock<Mutex<Vec<Setup>>> = LazyLock::new(Mutex::default);

#[derive(serde::Deserialize)]
struct DeviceCode {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    #[serde(default)]
    interval: Option<u64>,
}

/// Where Microsoft says to enter the code: one of its own sign-in pages.
fn microsoft_page(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str().is_some_and(|h| {
                ["microsoft.com", "microsoftonline.com"]
                    .iter()
                    .any(|d| h == *d || h.ends_with(&format!(".{d}")))
            })
    })
}

impl Daemon {
    /// `Request::AzureSetupBegin`.
    pub(super) async fn azure_setup_begin(
        self: &Arc<Self>,
        permission: &str,
        tenant: Option<&str>,
        label: Option<String>,
        redirect_uri: &str,
        p: &Principal,
    ) -> anyhow::Result<Response> {
        fleet_owner(p)?;
        let scope = scope_of(permission)?;
        let label = app_args(redirect_uri, label)?;
        let tenant = match tenant.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) if tenant_ok(t) => t.to_ascii_lowercase(),
            Some(t) => anyhow::bail!(
                "{t:?} is not a directory: its id (a GUID) or a domain such as example.onmicrosoft.com"
            ),
            None => "organizations".into(),
        };
        // The control plane keeps the app; nothing is asked of Microsoft elsewhere.
        if self.db.is_none() {
            anyhow::bail!("cloud accounts are kept on the fleet's control plane");
        }
        if let Response::AzureApps { apps } = self.azure_apps_reply(p)?
            && let Some(a) = apps.first()
        {
            anyhow::bail!(
                "the fleet has its Entra app already ({}, {}); another is added under Advanced",
                a.label,
                a.client_id
            );
        }
        if SETUPS
            .lock()
            .unwrap()
            .iter()
            .any(|s| matches!(s.stage, Stage::Waiting) && now() < s.started + MAX_SECS)
        {
            anyhow::bail!(
                "a Set up Azure is waiting for its sign-in already: finish or cancel it first"
            );
        }
        let authority = crate::azure::authority();
        let base = format!("{}/{tenant}/oauth2/v2.0", authority.trim_end_matches('/'));
        if !crate::azure::https_or_local(&base) {
            anyhow::bail!("{base} is not https");
        }
        let body: String = form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", GRAPH_CLI)
            .append_pair("scope", scope)
            .finish();
        let r = self
            .oauth_http
            .post(format!("{base}/devicecode"))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("Microsoft's sign-in could not be reached"))?;
        let status = r.status().as_u16();
        let bytes = crate::avatar::capped(r, 64 * 1024)
            .await
            .ok_or_else(|| anyhow::anyhow!("Microsoft answered too much"))?;
        let dc: DeviceCode = match serde_json::from_slice(&bytes) {
            Ok(d) if (200..300).contains(&status) => d,
            _ => {
                let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
                anyhow::bail!(
                    "Microsoft did not start the sign-in: {}",
                    v["error_description"]
                        .as_str()
                        .or(v["error"].as_str())
                        .map(|m| m.chars().take(300).collect::<String>())
                        .unwrap_or_else(|| format!("HTTP {status}"))
                );
            }
        };
        let ok_code = !dc.user_code.is_empty()
            && dc.user_code.len() <= 32
            && dc
                .user_code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok_code || !microsoft_page(&dc.verification_uri) || dc.device_code.is_empty() {
            anyhow::bail!("Microsoft's answer was not a sign-in code to enter at its own page");
        }
        let id = random_b64(12)?;
        let expires = now() + dc.expires_in.min(MAX_SECS);
        tracing::info!(id = %id, permission, "azure setup: waiting for the sign-in");
        let d = self.clone();
        let (setup, redirect, asked) = (id.clone(), redirect_uri.to_owned(), tenant.clone());
        let every = dc.interval.unwrap_or(5).clamp(1, 30);
        let task = tokio::spawn(async move {
            let stage = match d
                .azure_setup_run(
                    &setup,
                    &base,
                    &dc.device_code,
                    every,
                    expires,
                    scope,
                    &asked,
                    label,
                    &redirect,
                )
                .await
            {
                Ok((client_id, tid, account)) => Stage::Done(client_id, tid, account),
                Err(e) => {
                    tracing::warn!(id = %setup, "azure setup: {e:#}");
                    Stage::Failed(format!("{e:#}"))
                }
            };
            if let Some(s) = SETUPS
                .lock()
                .unwrap()
                .iter_mut()
                .find(|s| s.id == setup && matches!(s.stage, Stage::Waiting))
            {
                s.stage = stage;
            }
        });
        {
            let mut all = SETUPS.lock().unwrap();
            // Finished ones only make room: a waiting one is never dropped.
            all.retain(|s| matches!(s.stage, Stage::Waiting) || now() < s.started + 2 * MAX_SECS);
            while all.len() >= MAX_SETUPS {
                match all.iter().position(|s| !matches!(s.stage, Stage::Waiting)) {
                    Some(i) => {
                        all.remove(i);
                    }
                    None => break,
                }
            }
            all.push(Setup {
                id: id.clone(),
                by: p.clone(),
                started: now(),
                stage: Stage::Waiting,
                task: Some(task.abort_handle()),
            });
        }
        Ok(Response::AzureSetupStart {
            id,
            user_code: dc.user_code,
            verification_uri: dc.verification_uri,
            expires,
            scope: scope.to_owned(),
        })
    }

    /// Waits for the sign-in, makes the app and keeps it: its client id.
    #[allow(clippy::too_many_arguments)]
    async fn azure_setup_run(
        &self,
        id: &str,
        base: &str,
        device_code: &str,
        mut every: u64,
        expires: u64,
        scope: &str,
        tenant: &str,
        label: Option<String>,
        redirect_uri: &str,
    ) -> anyhow::Result<(String, String, Option<String>)> {
        let url = format!("{base}/token");
        let token = loop {
            if now() >= expires {
                anyhow::bail!("the sign-in was not finished in time: start again");
            }
            tokio::time::sleep(std::time::Duration::from_secs(every)).await;
            let body: String = form_urlencoded::Serializer::new(String::new())
                .append_pair("grant_type", "urn:ietf:params:oauth:grant-type:device_code")
                .append_pair("client_id", GRAPH_CLI)
                .append_pair("device_code", device_code)
                .finish();
            match crate::oauth::token_request(&self.oauth_http, &url, body, now()).await {
                Ok(f) => break f.access_token,
                Err(crate::oauth::RefreshError::Refused(w))
                    if w.starts_with("authorization_pending") => {}
                Err(crate::oauth::RefreshError::Refused(w)) if w.starts_with("slow_down") => {
                    every += 5
                }
                Err(crate::oauth::RefreshError::Failed(_)) => {}
                Err(crate::oauth::RefreshError::Refused(w)) => {
                    anyhow::bail!("Microsoft did not sign you in: {w}")
                }
            }
        };
        // The token must be Graph's, for the client dine asked through, and
        // carry the permission asked for; one dine cannot read is refused.
        let c = claims(&token)
            .ok_or_else(|| anyhow::anyhow!("Microsoft's answer was not a token dine could read"))?;
        let app = c["appid"]
            .as_str()
            .or(c["azp"].as_str())
            .unwrap_or_default();
        let aud = c["aud"].as_str().unwrap_or_default();
        let graph_aud = aud == "https://graph.microsoft.com"
            || aud == "https://graph.microsoft.com/"
            || aud == "00000003-0000-0000-c000-000000000000";
        if !app.eq_ignore_ascii_case(GRAPH_CLI) || !graph_aud {
            anyhow::bail!(
                "Microsoft's answer was not a Graph sign-in through the client dine asked for"
            );
        }
        let wanted_scope = scope.rsplit('/').next().unwrap_or(scope);
        if !c["scp"]
            .as_str()
            .unwrap_or_default()
            .split(' ')
            .any(|x| x.eq_ignore_ascii_case(wanted_scope))
        {
            anyhow::bail!(
                "the sign-in did not grant {wanted_scope}: accept it at Microsoft, or set up with Application.ReadWrite.All"
            );
        }
        let tid = c["tid"].as_str().unwrap_or_default().to_ascii_lowercase();
        if !dine_proto::cloud::guid(&tid) {
            anyhow::bail!("Microsoft's answer named no directory");
        }
        if dine_proto::cloud::guid(tenant) && tenant != tid {
            anyhow::bail!(
                "you signed in to another directory than the one named; nothing was made"
            );
        }
        let account = c["upn"]
            .as_str()
            .or(c["unique_name"].as_str())
            .filter(|a| a.len() <= 254 && !a.contains(char::is_control))
            .map(str::to_owned);
        let name = label.clone().unwrap_or_else(|| "dine".into());
        let key = new_app_key(&name).await?;
        // Cancelled while signing in: nothing is made.
        if !wanted(id) {
            anyhow::bail!("cancelled");
        }
        let made = graph_make_app(&self.oauth_http, &token, &name, redirect_uri, &key, scope).await;
        let client_id = match made {
            Ok(c) => c,
            Err(e) => {
                drop(token);
                return Err(e);
            }
        };
        let kept = self
            .azure_app_keep(&client_id, label, redirect_uri, Some(key))
            .await;
        if let Err(e) = kept {
            // Not kept: the app is deleted again, so none is left with no key.
            let gone = graph_delete_app(&self.oauth_http, &token, &client_id).await;
            drop(token);
            anyhow::bail!(
                "dine could not keep the app it made ({e:#}); {}",
                match gone {
                    true => "it deleted it again in Entra".to_owned(),
                    false => format!(
                        "delete the app {client_id} (\"dine ({name})\") in Entra > App registrations"
                    ),
                }
            );
        }
        drop(token);
        tracing::info!(client_id = %client_id, "azure setup: made the fleet's Entra app");
        Ok((client_id, tid, account))
    }

    /// `Request::AzureSetupCancel`.
    pub(super) fn azure_setup_cancel(&self, id: &str, p: &Principal) -> anyhow::Result<Response> {
        let mut all = SETUPS.lock().unwrap();
        let s = all
            .iter_mut()
            .find(|s| s.id == id && &s.by == p)
            .ok_or_else(|| anyhow::anyhow!("no Set up Azure {id}"))?;
        if matches!(s.stage, Stage::Waiting) {
            if let Some(t) = s.task.take() {
                t.abort();
            }
            s.stage = Stage::Cancelled;
            tracing::info!(id = %id, "azure setup cancelled");
        }
        Ok(Response::Ok)
    }

    /// `Request::AzureSetupStatus`.
    pub(super) fn azure_setup_status(&self, id: &str, p: &Principal) -> anyhow::Result<Response> {
        let (state, message, client, tenant, account) = {
            let all = SETUPS.lock().unwrap();
            let s = all
                .iter()
                .find(|s| s.id == id && &s.by == p)
                .ok_or_else(|| anyhow::anyhow!("no Set up Azure {id}: start again"))?;
            match &s.stage {
                Stage::Waiting if now() >= s.started + MAX_SECS => (
                    "failed",
                    Some("the sign-in was not finished in time: start again".to_owned()),
                    None,
                    None,
                    None,
                ),
                Stage::Waiting => ("waiting", None, None, None, None),
                Stage::Done(c, t, a) => ("done", None, Some(c.clone()), Some(t.clone()), a.clone()),
                Stage::Cancelled => ("cancelled", None, None, None, None),
                Stage::Failed(m) => ("failed", Some(m.clone()), None, None, None),
            }
        };
        let app = match client {
            None => None,
            Some(c) => match self.azure_apps_reply(p)? {
                Response::AzureApps { apps } => apps.into_iter().find(|a| a.client_id == c),
                _ => None,
            },
        };
        Ok(Response::AzureSetupState {
            id: id.to_owned(),
            state: state.into(),
            message,
            tenant,
            account,
            app,
        })
    }
}

/// Asks Graph for the fleet's app: multi-tenant, the dine app's callback as
/// its web redirect, dine's certificate as its only credential. Its client
/// id, or Graph's reason.
async fn graph_make_app(
    http: &reqwest::Client,
    token: &str,
    label: &str,
    redirect_uri: &str,
    key: &crate::azure_cert::AppKey,
    scope: &str,
) -> anyhow::Result<String> {
    let url = format!("{}/v1.0/applications", graph());
    if !crate::azure::https_or_local(&url) {
        anyhow::bail!("{url} is not https");
    }
    let body = serde_json::json!({
        "displayName": format!("dine ({label})"),
        "signInAudience": "AzureADMultipleOrgs",
        "web": { "redirectUris": [redirect_uri] },
        "keyCredentials": [{
            "type": "AsymmetricX509Cert",
            "usage": "Verify",
            "key": data_encoding::BASE64.encode(&key.cert_der()),
            "displayName": "dine certificate",
        }],
    });
    let r = http
        .post(&url)
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(body.to_string())
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| match e.is_timeout() {
            true => anyhow::anyhow!("Microsoft Graph did not answer in time: if an app named \"dine ({label})\" is in Entra > App registrations, delete it and set up again"),
            false => anyhow::anyhow!("Microsoft Graph could not be reached"),
        })?;
    let status = r.status().as_u16();
    let bytes = crate::avatar::capped(r, 1024 * 1024)
        .await
        .ok_or_else(|| anyhow::anyhow!("Microsoft Graph answered too much"))?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
    if !(200..300).contains(&status) {
        let hint = match scope.ends_with("AppRegistration.Create") {
            true => {
                " Set up Azure again with Application.ReadWrite.All, or make the app with scripts/azure-app.sh"
            }
            false => {
                " Ask the directory's admin (Application Administrator) to run Set up Azure, or make the app with scripts/azure-app.sh"
            }
        };
        anyhow::bail!(
            "Microsoft Graph did not make the app: {}.{hint}",
            arm_error(status, &v)
        );
    }
    let client_id = v["appId"].as_str().unwrap_or_default().to_ascii_lowercase();
    if !dine_proto::cloud::guid(&client_id) {
        anyhow::bail!(
            "Microsoft Graph's answer named no app: if an app named \"dine ({label})\" is in Entra > App registrations, delete it and set up again"
        );
    }
    // Made as asked: no secret, dine's certificate.
    if v["passwordCredentials"]
        .as_array()
        .is_some_and(|p| !p.is_empty())
    {
        anyhow::bail!(
            "Microsoft Graph made the app {client_id} with a secret: delete it in Entra and set up again"
        );
    }
    Ok(client_id)
}

/// Deletes app `client_id` with the setup's own token: whether it is gone.
async fn graph_delete_app(http: &reqwest::Client, token: &str, client_id: &str) -> bool {
    let url = format!("{}/v1.0/applications(appId='{client_id}')", graph());
    if !crate::azure::https_or_local(&url) || !dine_proto::cloud::guid(client_id) {
        return false;
    }
    http.delete(&url)
        .bearer_auth(token)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_entered_only_on_microsofts_own_pages() {
        assert!(microsoft_page("https://login.microsoft.com/device"));
        assert!(microsoft_page("https://microsoft.com/devicelogin"));
        assert!(microsoft_page(
            "https://login.microsoftonline.com/common/oauth2/deviceauth"
        ));
        assert!(!microsoft_page("http://microsoft.com/devicelogin"));
        assert!(!microsoft_page("https://microsoft.com.example.com/device"));
        assert!(!microsoft_page("https://evilmicrosoft.com/device"));
    }
}
