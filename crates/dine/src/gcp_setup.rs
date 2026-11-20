//! Connect Google Cloud: with an OAuth token the owner gave once (scope
//! cloud-platform, no refresh token), the control plane makes in their
//! project what lets it reach the project with no key at all, then the
//! token is revoked:
//!
//! 1. the APIs federation needs (IAM, IAM Credentials, STS), enabled;
//! 2. a workload identity pool and an OIDC provider holding dine's public
//!    key (uploaded, so Google never fetches anything from dine), which
//!    takes only tokens whose `sub` is this connection's;
//! 3. a service account, which only that subject may impersonate
//!    (`roles/iam.workloadIdentityUser` on the service account alone);
//! 4. the roles the owner picked, for that service account, on the project.
//!
//! Every call is one Google documents; each step's outcome is reported as
//! it goes, and what was made is listed whatever happens, so a failure
//! halfway says what stays in the project.

use crate::gcp::{Endpoints, Federation, google_error, safe_url};
use serde_json::{Value, json};
use std::time::Duration;

/// Roles that would let agents give themselves more than was picked: mint
/// other credentials, act as other service accounts, or change IAM.
pub const REFUSED_ROLES: &[&str] = &[
    "roles/owner",
    "roles/editor",
    "roles/iam.serviceAccountTokenCreator",
    "roles/iam.serviceAccountKeyAdmin",
    "roles/iam.serviceAccountAdmin",
    "roles/iam.serviceAccountUser",
    "roles/iam.workloadIdentityUser",
    "roles/iam.workloadIdentityPoolAdmin",
    "roles/iam.securityAdmin",
    "roles/iam.roleAdmin",
    "roles/iam.organizationRoleAdmin",
    "roles/resourcemanager.projectIamAdmin",
    "roles/resourcemanager.organizationAdmin",
    "roles/resourcemanager.folderAdmin",
];

/// Whether a role holding `permission` would let agents give themselves
/// more than was picked: change IAM anywhere, act as or mint credentials
/// for a service account, make or change roles or federation, run code as
/// another identity (VM metadata, Cloud Build, Deployment Manager), or
/// read secrets. Every role is checked against this, by its permissions as
/// Google lists them, before anything is made.
pub fn escalates(permission: &str) -> bool {
    const EXACT: &[&str] = &[
        "iam.serviceAccounts.actAs",
        "iam.serviceAccounts.getAccessToken",
        "iam.serviceAccounts.getOpenIdToken",
        "iam.serviceAccounts.signBlob",
        "iam.serviceAccounts.signJwt",
        "iam.serviceAccounts.implicitDelegation",
        "iam.serviceAccountKeys.create",
        "iam.roles.create",
        "iam.roles.update",
        "iam.workloadIdentityPools.create",
        "iam.workloadIdentityPools.update",
        "iam.workloadIdentityPoolProviders.create",
        "iam.workloadIdentityPoolProviders.update",
        "iam.workloadIdentityPoolProviderKeys.create",
        "compute.instances.setMetadata",
        "compute.projects.setCommonInstanceMetadata",
        "compute.instances.setServiceAccount",
        "cloudbuild.builds.create",
        "deploymentmanager.deployments.create",
        "deploymentmanager.deployments.update",
        "secretmanager.versions.access",
        "orgpolicy.policy.set",
        "run.jobs.runWithOverrides",
        "container.pods.create",
        "container.pods.exec",
        "compute.instances.osLogin",
        "compute.instances.osAdminLogin",
        "iap.tunnelInstances.accessViaIAP",
        "source.repos.update",
        "apikeys.keys.create",
        "cloudkms.cryptoKeyVersions.useToDecrypt",
    ];
    permission.ends_with(".setIamPolicy") || EXACT.contains(&permission)
}

/// The most roles one connection may have.
const MAX_ROLES: usize = 20;

/// A preset of what agents may do.
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub roles: &'static [&'static str],
    /// Also make a runtime service account with no roles (`dine-<hex>-run`)
    /// that agents deploy Cloud Run services as, and let dine's service
    /// account act as that one only. The project's default compute service
    /// account is never used: Google often gives it Editor.
    pub runtime: bool,
    /// The permissions of a role dine makes in the project for this preset,
    /// when no predefined role is narrow enough.
    pub own_role: &'static [&'static str],
}

/// Deploying and managing Cloud Run services, and nothing else:
/// `roles/run.developer` also runs existing jobs with other commands as
/// their own service accounts (`run.jobs.runWithOverrides`), so dine
/// makes this role instead. A revision still deploys only as a service
/// account dine's may act as: the runtime one.
pub const RUN_DEPLOYER: &[&str] = &[
    "run.services.create",
    "run.services.get",
    "run.services.list",
    "run.services.update",
    "run.services.delete",
    "run.revisions.get",
    "run.revisions.list",
    "run.revisions.delete",
    "run.configurations.get",
    "run.configurations.list",
    "run.routes.get",
    "run.routes.list",
    "run.locations.list",
    "run.operations.get",
    "run.operations.list",
    "resourcemanager.projects.get",
];

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "read-only",
        label: "Read-only",
        roles: &["roles/viewer"],
        runtime: false,
        own_role: &[],
    },
    Preset {
        id: "cloud-run",
        label: "Deploy to Cloud Run",
        roles: &["roles/artifactregistry.writer"],
        runtime: true,
        own_role: RUN_DEPLOYER,
    },
    Preset {
        id: "storage",
        label: "Cloud Storage objects",
        roles: &["roles/storage.objectUser"],
        runtime: false,
        own_role: &[],
    },
];

/// What `role` is wrong with, if anything: not a role name, or one that
/// lets agents escalate.
pub fn role_problem(role: &str) -> Option<String> {
    let name_ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    };
    let shape = match role.split('/').collect::<Vec<_>>().as_slice() {
        ["roles", n] => name_ok(n),
        ["projects" | "organizations", id, "roles", n] => {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && name_ok(n)
        }
        _ => false,
    };
    if !shape {
        return Some(format!(
            "{role:?} is not a role such as roles/viewer or projects/P/roles/custom"
        ));
    }
    if REFUSED_ROLES.contains(&role) {
        return Some(format!(
            "{role} is refused: it would let agents give themselves more access than you pick (mint credentials, act as other service accounts, or change IAM)"
        ));
    }
    None
}

/// What the owner picked: the roles, and the project.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub project_id: String,
    pub roles: Vec<String>,
    pub runtime: bool,
    /// The permissions of the role dine makes for the preset, if any.
    #[serde(default)]
    pub own_role: Vec<String>,
    /// Six hex digits naming this connection's pool and service account.
    pub short: String,
}

impl Plan {
    /// The plan for `preset` (if any) plus `roles`, checked.
    pub fn new(
        project_id: &str,
        preset: Option<&str>,
        roles: &[String],
        short: &str,
    ) -> Result<Plan, String> {
        let project_ok = (6..=30).contains(&project_id.len())
            && project_id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && project_id.starts_with(|c: char| c.is_ascii_lowercase());
        if !project_ok {
            return Err(format!(
                "{project_id:?} is not a Google Cloud project id (6 to 30 of a-z, 0-9 and -, starting with a letter)"
            ));
        }
        let p = match preset {
            None => None,
            Some(id) => Some(PRESETS.iter().find(|p| p.id == id).ok_or_else(|| {
                format!("no preset {id:?}: pick read-only, cloud-run or storage")
            })?),
        };
        let mut all: Vec<String> = p
            .map(|p| p.roles.iter().map(|r| r.to_string()).collect())
            .unwrap_or_default();
        for r in roles {
            if !all.contains(r) {
                all.push(r.clone());
            }
        }
        if all.is_empty() {
            return Err("pick what agents may do: a preset or at least one role".into());
        }
        if all.len() > MAX_ROLES {
            return Err(format!("at most {MAX_ROLES} roles"));
        }
        if let Some(why) = all.iter().find_map(|r| role_problem(r)) {
            return Err(why);
        }
        if let Some(r) = all.iter().find(|r| {
            r.starts_with("projects/") && !r.starts_with(&format!("projects/{project_id}/roles/"))
        }) {
            return Err(format!("{r} is a custom role of another project"));
        }
        Ok(Plan {
            project_id: project_id.to_owned(),
            roles: all,
            runtime: p.is_some_and(|p| p.runtime),
            own_role: p
                .map(|p| p.own_role.iter().map(|r| r.to_string()).collect())
                .unwrap_or_default(),
            short: short.to_owned(),
        })
    }

    pub fn pool(&self) -> String {
        format!("dine-{}", self.short)
    }

    pub fn account_id(&self) -> String {
        format!("dine-{}", self.short)
    }

    pub fn email(&self) -> String {
        format!(
            "{}@{}.iam.gserviceaccount.com",
            self.account_id(),
            self.project_id
        )
    }

    /// The role dine makes for the preset, by its full name, if any.
    pub fn own_role_name(&self) -> Option<String> {
        (!self.own_role.is_empty()).then(|| {
            format!(
                "projects/{}/roles/dineRunDeployer_{}",
                self.project_id, self.short
            )
        })
    }

    /// Every role granted: the picked ones and dine's own.
    pub fn granted(&self) -> Vec<String> {
        self.roles
            .iter()
            .cloned()
            .chain(self.own_role_name())
            .collect()
    }

    /// The runtime service account agents deploy Cloud Run services as.
    pub fn runtime_email(&self) -> String {
        format!(
            "{}-run@{}.iam.gserviceaccount.com",
            self.account_id(),
            self.project_id
        )
    }

    pub fn subject(&self) -> String {
        format!("dine:{}", self.short)
    }

    /// The issuer dine's tokens name. Google never fetches it: the
    /// provider is given dine's key itself.
    pub fn issuer(&self) -> String {
        format!("https://dine.invalid/gcp/{}", self.short)
    }
}

/// How far a connection got, each step as it is done.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Made {
    pub project_number: Option<String>,
    /// What was made in the project, in words, for the owner.
    pub steps: Vec<String>,
    pub federation: Option<Federation>,
}

/// The gcloud commands that remove what a connection made, for the owner
/// to run after disconnecting (dine keeps no access to do it).
pub fn cleanup_commands(project_id: &str, f: &Federation, email: &str) -> Vec<String> {
    let mut c: Vec<String> = f
        .roles
        .iter()
        .map(|r| {
            format!(
                "gcloud projects remove-iam-policy-binding {project_id} --member=serviceAccount:{email} --role={r}"
            )
        })
        .collect();
    for r in f
        .roles
        .iter()
        .filter(|r| r.contains("/roles/dineRunDeployer_"))
    {
        c.push(format!(
            "gcloud iam roles delete {} --project={project_id}",
            r.rsplit('/').next().unwrap_or_default()
        ));
    }
    if let Some(runtime) = &f.act_as {
        c.push(format!(
            "gcloud iam service-accounts delete {runtime} --project={project_id}"
        ));
    }
    c.push(format!(
        "gcloud iam service-accounts delete {email} --project={project_id}"
    ));
    c.push(format!(
        "gcloud iam workload-identity-pools delete {} --location=global --project={project_id}",
        f.pool
    ));
    c
}

/// Google with the owner's one-time token. Every call bills the target
/// project (`x-goog-user-project`), so the OAuth client's own project
/// needs none of these APIs.
pub struct Google<'a> {
    pub http: &'a reqwest::Client,
    pub e: &'a Endpoints,
    pub token: &'a str,
    pub project_id: &'a str,
    /// How long to wait for an operation, a new service account, IAM.
    pub patience: Duration,
}

impl Google<'_> {
    async fn send(
        &self,
        method: reqwest::Method,
        url: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), String> {
        self.send_billed(method, url, body, true).await
    }

    /// `send`, billing the target project when `billed`, else the OAuth
    /// client's own project, as Google does by default.
    async fn send_billed(
        &self,
        method: reqwest::Method,
        url: &str,
        body: Option<&Value>,
        billed: bool,
    ) -> Result<(u16, Value), String> {
        if !safe_url(url) {
            return Err(format!("{url:?} is not an https URL"));
        }
        let mut r = self
            .http
            .request(method, url)
            .bearer_auth(self.token)
            .timeout(Duration::from_secs(30));
        if billed {
            r = r.header("x-goog-user-project", self.project_id);
        }
        if let Some(b) = body {
            r = r
                .header("content-type", "application/json")
                .body(b.to_string());
        }
        let got = r
            .send()
            .await
            .map_err(|_| "Google could not be reached".to_owned())?;
        let status = got.status().as_u16();
        let bytes = crate::avatar::capped(got, 4 * 1024 * 1024)
            .await
            .ok_or_else(|| "Google's answer was cut off or too large".to_owned())?;
        if (200..=299).contains(&status) {
            return Ok((
                status,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            ));
        }
        Ok((status, json!({"why": google_error(status, &bytes)})))
    }

    async fn ok_unbilled(
        &self,
        method: reqwest::Method,
        url: &str,
        what: &str,
    ) -> Result<Value, String> {
        match self.send_billed(method, url, None, false).await? {
            (200..=299, v) => Ok(v),
            (_, v) => Err(format!(
                "{what}: Google answered {}",
                v["why"].as_str().unwrap_or("an error")
            )),
        }
    }

    async fn ok(
        &self,
        method: reqwest::Method,
        url: &str,
        body: Option<&Value>,
        what: &str,
    ) -> Result<Value, String> {
        match self.send(method, url, body).await? {
            (200..=299, v) => Ok(v),
            (_, v) => Err(format!(
                "{what}: Google answered {}",
                v["why"].as_str().unwrap_or("an error")
            )),
        }
    }

    /// Waits for long-running operation `op` (answered by a create) to be done.
    async fn wait(&self, base: &str, op: Value, what: &str) -> Result<(), String> {
        let until = std::time::Instant::now() + self.patience;
        let mut op = op;
        loop {
            if let Some(e) = op.get("error") {
                return Err(format!(
                    "{what}: {}",
                    e["message"].as_str().unwrap_or("it failed")
                ));
            }
            if op["done"].as_bool() == Some(true) {
                return Ok(());
            }
            let Some(name) = op["name"]
                .as_str()
                .filter(|n| !n.contains("..") && !n.starts_with('/'))
            else {
                // An answer that is not an operation: the thing itself.
                return Ok(());
            };
            if std::time::Instant::now() >= until {
                return Err(format!(
                    "{what}: Google had not finished after {} seconds",
                    self.patience.as_secs()
                ));
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            op = self
                .ok(
                    reqwest::Method::GET,
                    &format!("{base}/v1/{name}"),
                    None,
                    what,
                )
                .await?;
        }
    }

    /// Calls `f` until it stops answering what IAM says while a new thing
    /// is not visible everywhere yet (404, 400 "does not exist", 409 on an
    /// old etag), or `patience` runs out.
    async fn settle<T, F, Fut>(&self, mut f: F) -> Result<T, String>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T, (bool, String)>>,
    {
        let until = std::time::Instant::now() + self.patience;
        loop {
            match f().await {
                Ok(v) => return Ok(v),
                Err((true, _)) if std::time::Instant::now() < until => {
                    tokio::time::sleep(Duration::from_secs(2)).await
                }
                Err((_, why)) => return Err(why),
            }
        }
    }
}

/// Makes `plan` in the project with the owner's token. `jwks` is the
/// connection's signing key's public half, which the provider holds.
/// `progress` hears every step as it is done. What was made comes back
/// whatever happens, with why it stopped if it did.
pub async fn run(
    g: &Google<'_>,
    plan: &Plan,
    jwks: &Value,
    progress: &(dyn Fn(&Made) + Send + Sync),
) -> (Made, Result<(), String>) {
    let mut made = Made::default();
    let r = steps(g, plan, jwks, &mut made, progress).await;
    (made, r)
}

async fn steps(
    g: &Google<'_>,
    plan: &Plan,
    jwks: &Value,
    made: &mut Made,
    progress: &(dyn Fn(&Made) + Send + Sync),
) -> Result<(), String> {
    use reqwest::Method;
    let e = g.e;
    let p = &plan.project_id;
    let step = |made: &mut Made, s: String| {
        made.steps.push(s);
        progress(made);
    };
    // The project, and its number, which the pool's name holds. Read
    // billed to the project; if its Resource Manager API is off, billed to
    // the OAuth client's own project instead, once.
    let url = format!("{}/v1/projects/{p}", e.resource_manager);
    let project = match g.send(Method::GET, &url, None).await? {
        (200..=299, v) => v,
        (403, v)
            if v["why"].as_str().is_some_and(|w| {
                w.contains("SERVICE_DISABLED") || w.contains("has not been used")
            }) =>
        {
            g.ok_unbilled(Method::GET, &url, &format!("reading project {p}"))
                .await?
        }
        (_, v) => {
            return Err(format!(
                "reading project {p}: Google answered {}",
                v["why"].as_str().unwrap_or("an error")
            ));
        }
    };
    let number = project["projectNumber"]
        .as_str()
        .filter(|n| !n.is_empty() && n.len() <= 20 && n.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| format!("Google gave no number for project {p}"))?
        .to_owned();
    if project["lifecycleState"]
        .as_str()
        .is_some_and(|s| s != "ACTIVE")
    {
        return Err(format!("project {p} is not active"));
    }
    made.project_number = Some(number.clone());
    // The APIs the rest needs, the role check's IAM first among them.
    let services = [
        "iam.googleapis.com",
        "iamcredentials.googleapis.com",
        "sts.googleapis.com",
        "cloudresourcemanager.googleapis.com",
    ];
    let what = "enabling the IAM, IAM Credentials, STS and Resource Manager APIs";
    let op = g
        .ok(
            Method::POST,
            &format!(
                "{}/v1/projects/{number}/services:batchEnable",
                e.service_usage
            ),
            Some(&json!({"serviceIds": services})),
            what,
        )
        .await?;
    g.wait(&e.service_usage, op, what).await?;
    step(made, format!("Enabled {}", services.join(", ")));
    // Every role's permissions, as Google lists them, before anything is made.
    let refused = "nothing else was made (the APIs above stay enabled)";
    for role in &plan.roles {
        let r = g
            .ok(
                Method::GET,
                &format!("{}/v1/{role}", e.iam),
                None,
                &format!("reading role {role}"),
            )
            .await?;
        let Some(perms) = r["includedPermissions"].as_array() else {
            return Err(format!(
                "Google listed no permissions for {role}; {refused}"
            ));
        };
        let bad: Vec<&str> = perms
            .iter()
            .filter_map(|p| p.as_str())
            .filter(|p| escalates(p))
            .take(5)
            .collect();
        if !bad.is_empty() {
            return Err(format!(
                "{role} holds {}, which would let agents give themselves more than you picked; {refused}",
                bad.join(", ")
            ));
        }
    }
    step(
        made,
        format!(
            "Checked that {} cannot change IAM, act as other service accounts or mint credentials",
            plan.roles.join(", ")
        ),
    );

    let pools = format!(
        "{}/v1/projects/{p}/locations/global/workloadIdentityPools",
        e.iam
    );
    let pool = plan.pool();
    let op = g
        .ok(
            Method::POST,
            &format!("{pools}?workloadIdentityPoolId={pool}"),
            Some(&json!({"displayName": "dine", "description": "dine's agents, made by Connect Google Cloud"})),
            "making the workload identity pool",
        )
        .await?;
    g.wait(&e.iam, op, "making the workload identity pool")
        .await?;
    let f = Federation {
        project_number: number.clone(),
        pool: pool.clone(),
        provider: "dine".into(),
        issuer: plan.issuer(),
        subject: plan.subject(),
        roles: Vec::new(),
        act_as: None,
    };
    // Kept from here on, so a failure after lists the pool to remove.
    made.federation = Some(f.clone());
    step(made, format!("Made workload identity pool {pool}"));
    let provider = json!({
        "displayName": "dine",
        "description": "Trusts only dine's key, for one connection",
        "oidc": {"issuerUri": f.issuer, "jwksJson": jwks.to_string()},
        "attributeMapping": {"google.subject": "assertion.sub"},
        "attributeCondition": format!("assertion.sub == '{}'", f.subject),
    });
    let op = g
        .settle(|| async {
            match g
                .send(
                    Method::POST,
                    &format!(
                        "{pools}/{pool}/providers?workloadIdentityPoolProviderId={}",
                        f.provider
                    ),
                    Some(&provider),
                )
                .await
                .map_err(|w| (false, w))?
            {
                (200..=299, v) => Ok(v),
                (c, v) => Err((
                    c == 404,
                    format!(
                        "making the OIDC provider: Google answered {}",
                        v["why"].as_str().unwrap_or("an error")
                    ),
                )),
            }
        })
        .await?;
    g.wait(&e.iam, op, "making the OIDC provider").await?;
    step(
        made,
        format!(
            "Made OIDC provider {pool}/dine, trusting only dine's key and subject {}",
            f.subject
        ),
    );

    let sa = g
        .ok(
            Method::POST,
            &format!("{}/v1/projects/{p}/serviceAccounts", e.iam),
            Some(&json!({
                "accountId": plan.account_id(),
                "serviceAccount": {"displayName": "dine agents", "description": "Used by dine's agents through workload identity federation"},
            })),
            "making the service account",
        )
        .await?;
    let email = sa["email"].as_str().unwrap_or_default().to_owned();
    if email != plan.email() {
        return Err(format!(
            "Google made service account {email:?}, not {}",
            plan.email()
        ));
    }
    step(made, format!("Made service account {email}"));

    let sa_policy = json!({"policy": {"bindings": [{"role": "roles/iam.workloadIdentityUser", "members": [f.principal()]}]}});
    g.settle(|| async {
        match g
            .send(
                Method::POST,
                &format!(
                    "{}/v1/projects/{p}/serviceAccounts/{email}:setIamPolicy",
                    e.iam
                ),
                Some(&sa_policy),
            )
            .await
            .map_err(|w| (false, w))?
        {
            (200..=299, _) => Ok(()),
            (c, v) => Err((
                c == 404 || c == 400,
                format!(
                    "letting dine act as the service account: Google answered {}",
                    v["why"].as_str().unwrap_or("an error")
                ),
            )),
        }
    })
    .await?;
    step(
        made,
        format!("Let only dine's subject {} act as {email}", f.subject),
    );

    let member = format!("serviceAccount:{email}");
    if let Some(name) = plan.own_role_name() {
        if let Some(bad) = plan.own_role.iter().find(|p| escalates(p)) {
            return Err(format!("dine's own role would hold {bad}"));
        }
        let id = name.rsplit('/').next().unwrap_or_default().to_owned();
        g.ok(
            Method::POST,
            &format!("{}/v1/projects/{p}/roles", e.iam),
            Some(&json!({
                "roleId": id,
                "role": {
                    "title": "dine Cloud Run deployer",
                    "description": "Deploys Cloud Run services; made by Connect Google Cloud",
                    "includedPermissions": plan.own_role,
                    "stage": "GA",
                },
            })),
            "making dine's Cloud Run role",
        )
        .await?;
        if let Some(f) = made.federation.as_mut() {
            f.roles.push(name.clone());
        }
        step(
            made,
            format!("Made role {name} with only {}", plan.own_role.join(", ")),
        );
    }
    let granted = plan.granted();
    g.settle(|| async {
        let (c, mut policy) = g
            .send(
                Method::POST,
                &format!("{}/v1/projects/{p}:getIamPolicy", e.resource_manager),
                Some(&json!({"options": {"requestedPolicyVersion": 3}})),
            )
            .await
            .map_err(|w| (false, w))?;
        if !(200..=299).contains(&c) {
            return Err((
                false,
                format!(
                    "reading the project's IAM policy: Google answered {}",
                    policy["why"].as_str().unwrap_or("an error")
                ),
            ));
        }
        // Written back whole: only a policy Google really read, with its
        // etag and bindings, so a strange answer never replaces the project's.
        let whole = policy["etag"].as_str().is_some_and(|t| !t.is_empty())
            && policy["bindings"].as_array().is_some_and(|b| !b.is_empty());
        if !whole {
            return Err((
                false,
                "Google's answer for the project's IAM policy had no etag or bindings; nothing was granted".to_owned(),
            ));
        }
        add_bindings(&mut policy, &granted, &member);
        match g
            .send(
                Method::POST,
                &format!("{}/v1/projects/{p}:setIamPolicy", e.resource_manager),
                Some(&json!({"policy": policy})),
            )
            .await
            .map_err(|w| (false, w))?
        {
            (200..=299, _) => Ok(()),
            (c, v) => Err((
                c == 409 || c == 400,
                format!(
                    "granting the roles: Google answered {}",
                    v["why"].as_str().unwrap_or("an error")
                ),
            )),
        }
    })
    .await?;
    if let Some(f) = made.federation.as_mut() {
        f.roles = granted.clone();
    }
    step(
        made,
        format!("Granted {email} {} on project {p}", granted.join(", ")),
    );

    if plan.runtime {
        let runtime = plan.runtime_email();
        let made_sa = g
            .ok(
                Method::POST,
                &format!("{}/v1/projects/{p}/serviceAccounts", e.iam),
                Some(&json!({
                    "accountId": format!("{}-run", plan.account_id()),
                    "serviceAccount": {"displayName": "dine runtime", "description": "What dine's agents deploy Cloud Run services as; holds no roles"},
                })),
                "making the runtime service account",
            )
            .await?;
        if made_sa["email"].as_str() != Some(runtime.as_str()) {
            return Err(format!(
                "Google made a runtime service account other than {runtime}"
            ));
        }
        if let Some(f) = made.federation.as_mut() {
            f.act_as = Some(runtime.clone());
        }
        step(
            made,
            format!("Made runtime service account {runtime}, with no roles"),
        );
        let policy = json!({"policy": {"bindings": [{"role": "roles/iam.serviceAccountUser", "members": [member]}]}});
        g.settle(|| async {
            match g
                .send(
                    Method::POST,
                    &format!(
                        "{}/v1/projects/{p}/serviceAccounts/{runtime}:setIamPolicy",
                        e.iam
                    ),
                    Some(&policy),
                )
                .await
                .map_err(|w| (false, w))?
            {
                (200..=299, _) => Ok(()),
                (c, v) => Err((
                    c == 404 || c == 400,
                    format!(
                        "letting it deploy as the runtime service account: Google answered {}",
                        v["why"].as_str().unwrap_or("an error")
                    ),
                )),
            }
        })
        .await?;
        step(
            made,
            format!(
                "Let {email} deploy as {runtime} only (gcloud run deploy --service-account {runtime})"
            ),
        );
    }
    Ok(())
}

/// Adds `member` to each of `roles` in an IAM policy, keeping every
/// other binding (conditional ones included) as it was.
pub fn add_bindings(policy: &mut Value, roles: &[String], member: &str) {
    if !policy["bindings"].is_array() {
        policy["bindings"] = json!([]);
    }
    let bindings = policy["bindings"].as_array_mut().expect("an array");
    for role in roles {
        match bindings
            .iter_mut()
            .find(|b| b["role"] == role.as_str() && b.get("condition").is_none())
        {
            Some(b) => {
                let members = b["members"].as_array_mut();
                match members {
                    Some(m) if m.iter().any(|x| x == member) => {}
                    Some(m) => m.push(json!(member)),
                    None => b["members"] = json!([member]),
                }
            }
            None => bindings.push(json!({"role": role, "members": [member]})),
        }
    }
    if let Some(o) = policy.as_object_mut() {
        o.remove("why");
        // Conditional bindings need version 3 kept.
        o.insert("version".into(), json!(3));
    }
}

/// Revokes the owner's one-time token. Whether Google took it.
pub async fn revoke(http: &reqwest::Client, e: &Endpoints, token: &str) -> bool {
    safe_url(&e.revoke)
        && crate::connect::revoke(http, &e.revoke, token, "access_token", None)
            .await
            .is_ok()
}
