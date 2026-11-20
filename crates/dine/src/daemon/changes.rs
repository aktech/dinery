//! What agents changed: each project's files, commits and push status, and
//! the diff of one file, read by dine-guest inside the sandbox.

use super::Daemon;
use crate::model::sanitize_changes;
use crate::sandbox::As;
use dine_proto::changes::{MAX_DIFF, ProjectChanges};
use dine_proto::{Response, WorkspaceId};
use std::time::Duration;

const GIT_TIMEOUT: Duration = Duration::from_secs(20);

impl Daemon {
    pub(super) async fn changes(&self, id: &WorkspaceId) -> anyhow::Result<Response> {
        let w = self.require(id)?;
        let msb = self.msb_for(&w)?;
        let mut projects = Vec::new();
        for p in &w.projects {
            let dir = format!("/workspace/{}", p.name);
            let out = msb
                .exec_limited(
                    &id.sandbox_name(),
                    As::Agent,
                    &["dine-guest", "git", "changes", &dir, &p.name],
                    Some(GIT_TIMEOUT),
                )
                .await;
            // A project that is not a git repository has nothing to show.
            match out.map(|o| serde_json::from_str::<ProjectChanges>(o.trim())) {
                Ok(Ok(c)) => projects.push(sanitize_changes(c, &p.name)),
                Ok(Err(e)) => tracing::debug!("changes in {id}/{}: {e}", p.name),
                Err(e) => tracing::debug!("changes in {id}/{}: {e:#}", p.name),
            }
        }
        Ok(Response::Changes { projects })
    }

    pub(super) async fn diff(
        &self,
        id: &WorkspaceId,
        project: &str,
        path: &str,
    ) -> anyhow::Result<Response> {
        let w = self.require(id)?;
        if !w.projects.iter().any(|p| p.name == project) {
            anyhow::bail!("{id} has no project {project}");
        }
        let dir = format!("/workspace/{project}");
        let out = self
            .msb_for(&w)?
            .exec_limited(
                &id.sandbox_name(),
                As::Agent,
                &["dine-guest", "git", "diff", &dir, path],
                Some(GIT_TIMEOUT),
            )
            .await?;
        Ok(Response::Diff {
            text: crate::model::clip(&out, MAX_DIFF + 64),
        })
    }
}
