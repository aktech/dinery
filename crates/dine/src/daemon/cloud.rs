//! Cloud accounts' short-lived credentials. The control plane holds each
//! account's secret and mints from it, before they expire: a GCP access
//! token, an Azure token per resource, AWS session credentials. Workers get
//! only what was minted (`cp_credentials`), never the secret. Every machine
//! hands its running sandboxes' msb the newest tokens live; dined's own
//! proxies pick them up through `refresh_services`.

use super::{Daemon, now};
use crate::vault::{CloudState, Credential, Minted};
use dine_proto::cloud::CloudSpec;
use dine_proto::{SandboxState, WorkspaceId};
use std::sync::Arc;

const EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// What a GCP token is minted for unless the account names scopes.
const CLOUD_PLATFORM: &str = "https://www.googleapis.com/auth/cloud-platform";

/// The Azure resources (keys of `azure::RESOURCES`) an account serves.
pub(super) fn azure_keys(resources: &[String]) -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = resources
        .iter()
        .filter_map(|r| {
            crate::azure::resource(r)
                .or_else(|| crate::azure::RESOURCES.iter().find(|x| x.key == r))
        })
        .map(|r| r.key)
        .collect();
    if keys.is_empty() {
        keys.push("arm");
    }
    keys.dedup();
    keys
}

/// Whether `state` needs minting again at `now`: a token missing or near expiry.
fn due(spec: &CloudSpec, state: Option<&CloudState>, now: u64) -> bool {
    let minted = state.map(|s| s.minted.as_slice()).unwrap_or_default();
    let keys: Vec<String> = match spec {
        CloudSpec::Gcp { .. } => vec!["gcp".into()],
        CloudSpec::Azure { resources, .. } => azure_keys(resources)
            .into_iter()
            .map(String::from)
            .collect(),
        CloudSpec::Aws { .. } => vec!["aws".into()],
    };
    keys.iter().any(|k| {
        minted
            .iter()
            .find(|m| &m.key == k)
            .is_none_or(|m| m.expires <= now + crate::oauth::MARGIN_SECS)
    })
}

impl Daemon {
    /// On the control plane: mints for every cloud account among `names`
    /// (all, for `None`) whose credentials are missing or near expiry.
    pub(super) async fn mint_clouds(&self, names: Option<&[String]>) {
        if !self.is_control_plane() {
            return;
        }
        self.mint_accounts(names).await;
        self.mint_clusters(names).await;
    }

    async fn mint_clouds_only(&self, names: &[String]) {
        self.mint_accounts(Some(names)).await;
    }

    /// Cloud accounts among `names` (all, for `None`) that are due.
    async fn mint_accounts(&self, names: Option<&[String]>) {
        let accounts: Vec<Credential> = self
            .vault
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|c| names.is_none_or(|n| n.contains(&c.name)))
            .filter(|c| {
                c.cloud.as_ref().is_some_and(|s| {
                    !c.cloud_state.as_ref().is_some_and(|st| st.refused)
                        && due(s, c.cloud_state.as_ref(), now())
                })
            })
            .collect();
        for c in accounts {
            let Some(spec) = &c.cloud else { continue };
            let mut state = c.cloud_state.clone().unwrap_or_default();
            match self.mint_one(&c, spec, &mut state).await {
                Ok(()) => state.error = None,
                Err((why, refused)) => {
                    tracing::warn!("minting {}'s credentials: {why}", c.name);
                    state.error = Some(why);
                    state.refused = refused;
                }
            }
            if let Err(e) = self.vault.set_cloud_state(&c.name, &c.value, state) {
                tracing::error!("storing {}'s minted credentials: {e}", c.name);
            }
        }
    }

    /// Managed clusters (EKS, GKE, AKS) among `names` whose token is due:
    /// made from their cloud account, after that account was minted.
    async fn mint_clusters(&self, names: Option<&[String]>) {
        let all = self.vault.list().unwrap_or_default();
        let due: Vec<&Credential> = all
            .iter()
            .filter(|c| names.is_none_or(|n| n.contains(&c.name)))
            .filter(|c| c.kube.as_ref().is_some_and(|k| k.cloud.is_some()))
            .filter(|c| {
                c.cloud_state
                    .as_ref()
                    .and_then(|s| s.minted.iter().find(|m| m.key == "kube"))
                    .is_none_or(|m| m.expires <= now() + crate::oauth::MARGIN_SECS)
            })
            .collect();
        for c in due {
            let Some(kc) = c.kube.as_ref().and_then(|k| k.cloud.as_ref()) else {
                continue;
            };
            // Its account first: the cluster's token is made from it.
            self.mint_clouds_only(std::slice::from_ref(&kc.account))
                .await;
            let account = self
                .vault
                .list()
                .unwrap_or_default()
                .into_iter()
                .find(|a| a.name == kc.account);
            let mut state = c.cloud_state.clone().unwrap_or_default();
            match account {
                None => state.error = Some(format!("its cloud account {} is gone", kc.account)),
                Some(a) => match self.cluster_token(&kc.login, &a).await {
                    Ok(m) => {
                        state.minted.retain(|x| x.key != "kube");
                        state.minted.push(m);
                        state.error = None;
                    }
                    Err(why) => {
                        tracing::warn!("making {}'s token: {why}", c.name);
                        state.error = Some(why);
                    }
                },
            }
            if let Err(e) = self.vault.set_cloud_state(&c.name, &c.value, state) {
                tracing::error!("storing {}'s token: {e}", c.name);
            }
        }
    }

    /// The token a managed cluster takes, from cloud account `a`.
    async fn cluster_token(
        &self,
        login: &crate::kubeconfig::CloudLogin,
        a: &Credential,
    ) -> Result<Minted, String> {
        use crate::kubeconfig::CloudLogin;
        let minted = |key: &str| {
            a.cloud_state
                .as_ref()
                .and_then(|s| s.minted.iter().find(|m| m.key == key).cloned())
                .ok_or_else(|| {
                    let why = a.cloud_state.as_ref().and_then(|s| s.error.clone());
                    format!(
                        "its cloud account {} has no credentials yet{}",
                        a.name,
                        why.map(|w| format!(": {w}")).unwrap_or_default()
                    )
                })
        };
        let token = |token: String, expires: u64| Minted {
            key: "kube".into(),
            token,
            expires,
            hosts: Vec::new(),
        };
        match (login, &a.cloud) {
            (CloudLogin::Eks { cluster, region }, Some(CloudSpec::Aws { .. })) => {
                let m = minted("aws")?;
                let creds = crate::aws_sts::session(&m).ok_or("its AWS session is unreadable")?;
                let expires = m.expires.min(now() + crate::aws_sts::EKS_TOKEN_SECS);
                Ok(token(
                    crate::aws_sts::eks_token(&creds, cluster, region, now()),
                    expires,
                ))
            }
            (CloudLogin::Gke, Some(CloudSpec::Gcp { .. })) => {
                let m = minted("gcp")?;
                Ok(token(m.token, m.expires))
            }
            (
                CloudLogin::Aks { server_id },
                Some(CloudSpec::Azure {
                    tenant_id,
                    client_id,
                    ..
                }),
            ) => {
                let sp = self
                    .azure_principal(a, tenant_id, client_id)
                    .map_err(|(w, _)| w)?;
                let fresh = crate::azure::mint_scope(
                    &self.oauth_http,
                    &sp,
                    &format!("{server_id}/.default"),
                    now(),
                )
                .await
                .map_err(|e| match e {
                    crate::oauth::RefreshError::Refused(w)
                    | crate::oauth::RefreshError::Failed(w) => w,
                })?;
                Ok(token(fresh.access_token, fresh.expires))
            }
            _ => Err(format!(
                "{} is not an account of this cluster's cloud",
                a.name
            )),
        }
    }

    async fn mint_one(
        &self,
        c: &Credential,
        spec: &CloudSpec,
        state: &mut CloudState,
    ) -> Result<(), (String, bool)> {
        use crate::oauth::RefreshError;
        let err = |e: RefreshError| match e {
            RefreshError::Refused(w) => (w, true),
            RefreshError::Failed(w) => (w, false),
        };
        let keep = |state: &mut CloudState, m: Minted| {
            state.minted.retain(|x| x.key != m.key);
            state.minted.push(m);
        };
        match spec {
            CloudSpec::Gcp {
                scopes,
                client_email,
                federation: Some(f),
                ..
            } => {
                let key =
                    crate::oidc_issuer::SigningKey::from_value(&c.value).map_err(|e| (e, true))?;
                let scopes = match scopes.is_empty() {
                    true => vec![CLOUD_PLATFORM.to_string()],
                    false => scopes.clone(),
                };
                let fresh = crate::gcp::federated_mint(
                    &self.oauth_http,
                    &crate::gcp::Endpoints::from_env(),
                    f,
                    &key,
                    client_email,
                    &scopes,
                    now(),
                )
                .await
                .map_err(err)?;
                state.project_number = Some(f.project_number.clone());
                keep(
                    state,
                    Minted {
                        key: "gcp".into(),
                        token: fresh.access_token,
                        expires: fresh.expires,
                        hosts: vec!["*.googleapis.com".into()],
                    },
                );
            }
            CloudSpec::Gcp {
                scopes, project_id, ..
            } => {
                let json = data_encoding::BASE64
                    .decode(c.value.as_bytes())
                    .ok()
                    .and_then(|b| String::from_utf8(b).ok())
                    .ok_or(("the stored key is not readable".to_string(), true))?;
                let key = crate::gcp::ServiceAccountKey::parse(&json).map_err(|e| (e, true))?;
                let scopes = match scopes.is_empty() {
                    true => vec![CLOUD_PLATFORM.to_string()],
                    false => scopes.clone(),
                };
                let fresh = crate::gcp::mint(&self.oauth_http, &key, &scopes, now())
                    .await
                    .map_err(err)?;
                if state.project_number.is_none() {
                    state.project_number =
                        project_number(&self.oauth_http, project_id, &fresh.access_token).await;
                }
                keep(
                    state,
                    Minted {
                        key: "gcp".into(),
                        token: fresh.access_token,
                        expires: fresh.expires,
                        hosts: vec!["*.googleapis.com".into()],
                    },
                );
            }
            CloudSpec::Azure {
                tenant_id,
                client_id,
                resources,
                ..
            } => {
                let sp = self.azure_principal(c, tenant_id, client_id)?;
                for k in azure_keys(resources) {
                    let r = crate::azure::RESOURCES
                        .iter()
                        .find(|r| r.key == k)
                        .expect("a known key");
                    let fresh = crate::azure::mint(&self.oauth_http, &sp, r, now())
                        .await
                        .map_err(err)?;
                    keep(
                        state,
                        Minted {
                            key: k.into(),
                            token: fresh.access_token,
                            expires: fresh.expires,
                            hosts: r.hosts.iter().map(|h| h.to_string()).collect(),
                        },
                    );
                }
            }
            CloudSpec::Aws {
                role_arn: Some(role_arn),
                roles_anywhere: Some(ra),
                ..
            } => {
                let keys =
                    crate::rolesanywhere::Keys::from_value(&c.value).map_err(|e| (e, true))?;
                let session = crate::rolesanywhere::Session {
                    region: ra.region.clone(),
                    trust_anchor_arn: ra.trust_anchor_arn.clone(),
                    profile_arn: ra.profile_arn.clone(),
                    role_arn: role_arn.clone(),
                };
                let m = crate::rolesanywhere::mint(&self.oauth_http, &session, &keys, now())
                    .await
                    .map_err(err)?;
                keep(state, m);
            }
            CloudSpec::Aws { .. } => {
                let m = crate::aws_sts::mint(&self.oauth_http, spec, &c.value, now())
                    .await
                    .map_err(err)?;
                keep(state, m);
            }
        }
        Ok(())
    }

    /// On every machine: the control plane mints what is due, and every
    /// running sandbox's msb gets the newest tokens it holds, live.
    pub(super) async fn cloud_loop(self: Arc<Self>) {
        let mut delivered: std::collections::HashMap<(WorkspaceId, String, String), u64> =
            Default::default();
        let mut changes = self.subscribe();
        loop {
            self.mint_clouds(None).await;
            let live: Vec<crate::model::Workspace> = self
                .workspaces
                .lock()
                .unwrap()
                .values()
                .filter(|w| matches!(w.state, SandboxState::Running))
                .cloned()
                .collect();
            delivered.retain(|(ws, _, _), _| live.iter().any(|w| &w.id == ws));
            for w in &live {
                let Ok(granted) = self.held_credentials(w) else {
                    continue;
                };
                for c in granted.iter().filter(|c| c.cloud.is_some()) {
                    let minted = c
                        .cloud_state
                        .as_ref()
                        .map(|s| s.minted.clone())
                        .unwrap_or_default();
                    for m in minted.iter().filter(|m| !m.hosts.is_empty()) {
                        let key = (w.id.clone(), c.name.clone(), m.key.clone());
                        if delivered.get(&key) == Some(&m.expires) {
                            continue;
                        }
                        match self.rotate_minted(w, &c.name, m).await {
                            Ok(()) => {
                                delivered.insert(key, m.expires);
                            }
                            Err(e) => tracing::warn!(
                                "giving {} the new {} token of {}: {e:#}",
                                w.id,
                                m.key,
                                c.name
                            ),
                        }
                    }
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(EVERY) => {}
                _ = changes.changed() => {}
            }
        }
    }

    async fn rotate_minted(
        &self,
        w: &crate::model::Workspace,
        credential: &str,
        m: &Minted,
    ) -> anyhow::Result<()> {
        let msb = self.msb_for(w)?;
        let secrets = crate::policy::rotate_minted_args(credential, m);
        if let Err(e) = self.refresh_guard(&w.id) {
            tracing::warn!(
                "giving {}'s API guard the new token of {credential}: {e:#}",
                w.id
            );
        }
        if secrets.is_empty() {
            return Ok(());
        }
        msb.modify(
            &w.id.sandbox_name(),
            &crate::sandbox::Modify {
                secrets: &secrets,
                ..Default::default()
            },
        )
        .await
    }
}

/// A GCP project's number, which gcloud needs from the metadata server,
/// read with a minted token. `None` when the account may not read it.
async fn project_number(http: &reqwest::Client, project: &str, token: &str) -> Option<String> {
    let base = std::env::var("DINE_GCP_RESOURCE_MANAGER")
        .unwrap_or_else(|_| "https://cloudresourcemanager.googleapis.com".into());
    let r = http
        .get(format!("{base}/v1/projects/{project}"))
        .bearer_auth(token)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    let text = r.error_for_status().ok()?.text().await.ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["projectNumber"]
        .as_str()
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
}

impl Daemon {
    /// What each sandbox's AWS proxy hands the calls an access-key
    /// account's session cannot make: signed here on the control plane,
    /// else passed to it over the fleet link. Holds dined weakly, so a
    /// proxy never keeps it alive.
    pub(super) fn aws_relay(self: &Arc<Self>) -> crate::aws_proxy::Relay {
        let d = Arc::downgrade(self);
        Arc::new(move |r: crate::aws_proxy::Relayed| {
            let d = d.clone();
            Box::pin(async move {
                let d = d.upgrade().ok_or_else(|| "dined is stopping".to_string())?;
                if d.is_control_plane() {
                    return d.sign_aws(r).await;
                }
                let request = dine_proto::control::Secret(
                    serde_json::to_string(&r).map_err(|e| e.to_string())?,
                );
                match d
                    .ask_cp_ok(&dine_proto::Request::CpAwsSign { request })
                    .await
                    .map_err(|e| format!("{e:#}"))?
                {
                    dine_proto::Response::AwsSigned { answer } => {
                        serde_json::from_str(&answer.0).map_err(|e| e.to_string())
                    }
                    other => Err(format!("the control plane answered {other:?}")),
                }
            })
        })
    }

    /// On the control plane: signs a relayed AWS call with its account's
    /// long-lived key, which never leaves this machine. Only an access-key
    /// account's, only a call its session cannot make, held to the
    /// account's limits and to the calls dine never makes
    /// (`aws_proxy::sign_with_key` checks them again).
    pub(super) async fn sign_aws(
        &self,
        r: crate::aws_proxy::Relayed,
    ) -> Result<crate::aws_proxy::Answered, String> {
        if !self.is_control_plane() {
            return Err("only the control plane holds AWS keys".into());
        }
        let c = self
            .vault
            .list()
            .map_err(|e| format!("{e:#}"))?
            .into_iter()
            .find(|c| c.name == r.credential)
            .ok_or_else(|| format!("no credential {}", r.credential))?;
        let Some(
            spec @ CloudSpec::Aws {
                services,
                regions,
                actions,
                ..
            },
        ) = &c.cloud
        else {
            return Err(format!("{} is not an AWS account", c.name));
        };
        let key = crate::aws_sts::long_lived_key(spec, &c.value).ok_or_else(|| {
            format!(
                "{} reaches AWS through a role, whose session makes every call",
                c.name
            )
        })?;
        let limits = crate::aws_proxy::Limits {
            services: services.clone(),
            regions: regions.clone(),
            actions: actions.clone(),
        };
        crate::aws_proxy::sign_with_key(&key, super::services::aws_endpoint(), &limits, r).await
    }
}
