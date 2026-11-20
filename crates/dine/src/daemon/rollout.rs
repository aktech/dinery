//! A deploy reaches running sandboxes on its own (docs/deploy.md). dine-
//! guest is copied into a sandbox when it boots; after dined starts with
//! another build of it, this copies the new build into every running
//! sandbox and moves each agent's session onto it, so a fix in the session
//! server needs no one to stop and start anything.
//!
//! An agent is moved only when it is idle (and has been for `QUIET`), its
//! harness resumes its conversation, dine is not stopping, no terminal is
//! attached to it and its session runs nothing but its program and its MCP
//! servers (`busy`): a build it left running in the background after its
//! turn ended would be cut off. Its program
//! is ended and started again in its own conversation, as after a restart,
//! with nothing typed into it; while that happens its session's exit and
//! start are not shown, so its status stays idle and no crash is counted.
//! A working or waiting agent is moved once it is idle. A command-line
//! agent, which would start over, keeps its session until the sandbox
//! next starts.

use super::Daemon;
use crate::model::Workspace;
use crate::sandbox::{As, GUEST_BIN};
use dine_proto::{AgentId, AgentStatus, SandboxState};
use std::sync::Arc;
use std::time::Duration;

/// How long after dined starts the rollout waits, so a deploy's gate
/// (`dine deploy-check compare`) sees every agent as it was first.
const DELAY: Duration = Duration::from_secs(180);
/// How often it looks again for sandboxes and agents left on an old build.
const EVERY: Duration = Duration::from_secs(30);
/// How long an agent must have been idle before its session is moved.
const QUIET: Duration = Duration::from_secs(60);
/// How long a moved agent's new session has to say what it does.
const HANDOVER_MAX: Duration = Duration::from_secs(90);

fn ms_env(var: &str) -> Option<Duration> {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_millis)
}

/// The SHA-256 of the file at `path`, hex: a build of dine-guest, as
/// `dine-guest health` reports its own (`GuestHealth::guest`).
pub(super) fn build_of(path: &std::path::Path) -> std::io::Result<String> {
    use sha2::Digest;
    let bytes = std::fs::read(path)?;
    Ok(sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

impl Daemon {
    pub(super) async fn rollout_loop(self: Arc<Self>) {
        let Some(build) = self.guest_build.clone() else {
            return;
        };
        let wait = ms_env("DINE_GUEST_ROLLOUT_MS");
        tokio::time::sleep(wait.unwrap_or(DELAY)).await;
        let quiet = ms_env("DINE_GUEST_QUIET_MS").unwrap_or(QUIET);
        loop {
            if !self.draining() {
                let ids: Vec<_> = self
                    .workspaces
                    .lock()
                    .unwrap()
                    .values()
                    .filter(|w| w.state == SandboxState::Running)
                    .map(|w| w.id.clone())
                    .collect();
                for id in ids {
                    if let Err(e) = self.roll_out(&id, &build, quiet).await {
                        tracing::warn!("{id}: moving it onto the new dine-guest: {e:#}");
                    }
                }
            }
            tokio::time::sleep(wait.unwrap_or(EVERY)).await;
        }
    }

    /// Brings running sandbox `id` onto dine-guest `build`: the binary,
    /// then each idle agent's session.
    async fn roll_out(
        self: &Arc<Self>,
        id: &dine_proto::WorkspaceId,
        build: &str,
        quiet: Duration,
    ) -> anyhow::Result<()> {
        let Some(w) = self.get(id).filter(|w| w.state == SandboxState::Running) else {
            return Ok(());
        };
        if self.pausing(id) {
            return Ok(());
        }
        let live: Vec<&crate::model::Agent> = w
            .agents
            .iter()
            .filter(|a| !a.stopped && !matches!(a.status, AgentStatus::Exited { .. }))
            .collect();
        let sessions: Vec<String> = live.iter().map(|a| w.agent_id(a).to_string()).collect();
        let h = self.health_of(&w, &sessions).await?;
        if h.guest.as_deref() != Some(build) {
            self.install_guest(&w).await?;
            tracing::info!("{id}: installed the new dine-guest");
        }
        let now = super::now_ms();
        for a in live {
            let agent = w.agent_id(a);
            let Some(sh) = h.sessions.get(&agent.to_string()) else {
                continue;
            };
            if !sh.server || sh.guest.as_deref() == Some(build) {
                continue;
            }
            if !crate::pause::resumes(a) {
                tracing::debug!(
                    "{agent}: a command line keeps its session until its sandbox starts again"
                );
                continue;
            }
            let idle = a.status == AgentStatus::Idle
                && a.stalled_since.is_none()
                && a.since
                    .is_some_and(|t| now.saturating_sub(t) >= quiet.as_millis() as u64);
            if !idle {
                continue;
            }
            match self.work_running(&w, Some(&agent)).await {
                Some(why) => {
                    tracing::debug!("{agent}: not moved onto the new dine-guest yet: {why}")
                }
                None => self.hand_over(&agent).await?,
            }
        }
        Ok(())
    }

    /// Copies dine-guest in next to the old one and renames it over it, so
    /// a program the old one runs never sees a half-written file.
    async fn install_guest(&self, w: &Workspace) -> anyhow::Result<()> {
        let msb = self.msb_for(w)?;
        let name = w.id.sandbox_name();
        let next = format!("{GUEST_BIN}.new");
        msb.copy_in(&self.guest_bin, &name, &next).await?;
        msb.exec(
            &name,
            As::Root,
            &[
                "sh",
                "-c",
                "chmod 755 \"$1\" && mv -f \"$1\" \"$2\"",
                "sh",
                &next,
                GUEST_BIN,
            ],
        )
        .await?;
        Ok(())
    }

    /// Moves idle `agent` onto a new session of the installed dine-guest,
    /// in its own conversation, unseen.
    async fn hand_over(self: &Arc<Self>, agent: &AgentId) -> anyhow::Result<()> {
        if let Err(e) = self.checkpoint_now(&agent.workspace).await {
            tracing::warn!("checkpoint before moving {agent} onto the new dine-guest: {e:#}");
        }
        let lock = self.lock_for(&agent.workspace);
        let _held = lock.lock().await;
        let w = self.require(&agent.workspace)?;
        let Some(a) = w.agents.iter().find(|a| a.index == agent.index).cloned() else {
            return Ok(());
        };
        // Checked again under the lock: it may have begun a turn.
        if w.state != SandboxState::Running || a.stopped || a.status != AgentStatus::Idle {
            return Ok(());
        }
        // And nothing it started runs, nobody is attached, just before.
        if let Some(why) = self.work_running(&w, Some(agent)).await {
            tracing::debug!("{agent}: not moved onto the new dine-guest yet: {why}");
            return Ok(());
        }
        let msb = self.msb_for(&w)?;
        let (name, session) = (w.id.sandbox_name(), agent.to_string());
        self.handing_over.lock().unwrap().insert(agent.clone());
        let moved = async {
            msb.exec(
                &name,
                As::Agent,
                &["dine-guest", "session", "kill", &session],
            )
            .await?;
            // Its server serves the exit until ended; then the id is free.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
            while msb
                .exec(
                    &name,
                    As::Agent,
                    &["dine-guest", "session", "end", &session],
                )
                .await
                .is_err()
            {
                anyhow::ensure!(
                    tokio::time::Instant::now() < deadline,
                    "its program did not end"
                );
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            self.start_agent(&msb, &w, &a, true).await
        }
        .await;
        if let Err(e) = moved {
            self.handing_over.lock().unwrap().remove(agent);
            return Err(e);
        }
        tracing::info!("{agent}: moved onto the new dine-guest, in its own conversation");
        // Its new session says what it does soon; if not, it shows again.
        let d = self.clone();
        let agent = agent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(HANDOVER_MAX).await;
            d.handing_over.lock().unwrap().remove(&agent);
        });
        Ok(())
    }

    /// Whether `status` from `agent`'s session is the old session ending or
    /// the new one starting during a handover, not shown. The first other
    /// status ends the handover.
    pub(super) fn hidden_by_handover(&self, agent: &AgentId, status: AgentStatus) -> bool {
        let mut h = self.handing_over.lock().unwrap();
        if !h.contains(agent) {
            return false;
        }
        match status {
            AgentStatus::Exited { .. } | AgentStatus::Starting => true,
            _ => {
                h.remove(agent);
                false
            }
        }
    }
}
