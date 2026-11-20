//! Watches the disk dined's state and the sandboxes live on (`crate::disk`):
//! every minute it checks the free space, and when it turns low it finds
//! the biggest folders and tells the owner, once until it recovers.

use super::Daemon;
use crate::notify::Audience;
use dine_proto::notify::EventKind;
use dine_proto::{DirUse, MachineDisk, WorkspaceId};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the free space is checked.
const EVERY: Duration = Duration::from_secs(60);
/// What a new sandbox is counted as taking at first: its clone and the
/// base's changes, before it writes anything of its own.
const NEW_SANDBOX_MIB: u64 = 1024;
/// How long a walk for the biggest folders is reused.
const BIGGEST_FOR: Duration = Duration::from_secs(30 * 60);

fn biggest_for() -> Duration {
    std::env::var("DINE_DISK_BIGGEST_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(BIGGEST_FOR, Duration::from_millis)
}

#[derive(Default)]
pub(super) struct Seen {
    watch: crate::disk::Watch,
    biggest: Option<(Instant, Vec<DirUse>)>,
    /// What each sandbox's folder took at the last check.
    sandboxes: std::collections::BTreeMap<WorkspaceId, u64>,
}

impl Daemon {
    /// dined's state folder.
    fn data_dir(&self) -> PathBuf {
        self.fleet_path
            .parent()
            .map_or_else(|| PathBuf::from("."), PathBuf::from)
    }

    /// dined's state folder, the sandboxes' and the home folder: what a
    /// walk for the biggest folders looks under.
    fn disk_roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.data_dir(), self.msb.disk_dir()];
        if let Some(home) = std::env::var_os("HOME") {
            roots.push(home.into());
        }
        roots
    }

    /// What sandbox `id` took on disk at the last check.
    pub(super) fn sandbox_disk(&self, id: &WorkspaceId) -> Option<u64> {
        self.disk.lock().unwrap().sandboxes.get(id).copied()
    }

    /// Measures every sandbox's folder: its disk, logs and snapshots.
    async fn measure_sandboxes(&self) {
        let dirs: Vec<(WorkspaceId, PathBuf)> = self
            .workspaces
            .lock()
            .unwrap()
            .keys()
            .map(|id| (id.clone(), self.msb.sandbox_dir(&id.sandbox_name())))
            .collect();
        let found = tokio::task::spawn_blocking(move || {
            // All of them within 20 s, so the low check is never held up long.
            let deadline = Instant::now() + Duration::from_secs(20);
            dirs.into_iter()
                .filter_map(|(id, dir)| {
                    let left = deadline.saturating_duration_since(Instant::now());
                    let budget = crate::disk::Budget {
                        entries: 200_000,
                        time: left.min(Duration::from_secs(5)),
                    };
                    Some((id, crate::disk::used_mib(&dir, budget)?))
                })
                .collect()
        })
        .await
        .unwrap_or_default();
        self.disk.lock().unwrap().sandboxes = found;
    }

    /// The disk now: of dined's state folder and the sandboxes', the one
    /// with less free. The biggest folders are those of the last low check.
    pub(super) fn machine_disk(&self) -> Option<MachineDisk> {
        let roots = [self.data_dir(), self.msb.disk_dir()];
        let (path, (total_mib, free_mib)) = roots
            .iter()
            .filter_map(|p| Some((p, crate::disk::space(p)?)))
            .min_by_key(|(_, (_, free))| *free)?;
        let sandboxes_mib = self.disk.lock().unwrap().sandboxes.values().sum();
        let mut d = MachineDisk {
            sandboxes_mib,
            path: path.display().to_string(),
            total_mib,
            free_mib,
            low_below_mib: crate::disk::low_below_mib(total_mib),
            floor_mib: crate::disk::floor_mib(total_mib),
            biggest: Vec::new(),
        };
        if d.low() {
            d.biggest = self
                .disk
                .lock()
                .unwrap()
                .biggest
                .as_ref()
                .map(|(_, b)| b.clone())
                .unwrap_or_default();
        }
        Some(d)
    }

    /// Refuses a new sandbox when its first gigabyte would take the disk
    /// under the floor kept free for the agents already running, counting
    /// a gigabyte for each sandbox in `all` still being made and not yet
    /// measured. `disk` is read before the caller takes the lock, so no
    /// filesystem call runs under it. Starting, resuming and running
    /// sandboxes are never refused for it.
    pub(super) fn admit_disk(
        &self,
        disk: Option<&MachineDisk>,
        all: &std::collections::BTreeMap<WorkspaceId, crate::model::Workspace>,
    ) -> anyhow::Result<()> {
        let Some(d) = disk else {
            return Ok(());
        };
        let measured = &self.disk.lock().unwrap().sandboxes;
        let pending = all
            .values()
            .filter(|w| {
                w.state == dine_proto::SandboxState::Creating && !measured.contains_key(&w.id)
            })
            .count() as u64;
        let needs = NEW_SANDBOX_MIB.saturating_mul(pending + 1);
        if d.free_mib >= d.floor_mib.saturating_add(needs) {
            return Ok(());
        }
        let size = crate::resize::size64;
        // Who starts it may be a member: the host's folders are not
        // theirs to see (the owner gets them in the notice and dine doctor).
        let why = format!(
            "{} has {} of free disk and keeps {} free so running agents go on writing: no new sandbox until its owner frees space (dine doctor there names the biggest folders).",
            self.name(),
            size(d.free_mib),
            size(d.floor_mib)
        );
        anyhow::bail!(why)
    }

    pub(super) async fn disk_loop(self: Arc<Self>) {
        let every = std::env::var("DINE_DISK_EVERY_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .map_or(EVERY, Duration::from_millis)
            .max(Duration::from_millis(100));
        loop {
            self.check_disk().await;
            tokio::time::sleep(every).await;
        }
    }

    async fn check_disk(&self) {
        self.measure_sandboxes().await;
        let Some(d) = self.machine_disk() else { return };
        let stale = self
            .disk
            .lock()
            .unwrap()
            .biggest
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() > biggest_for());
        if d.low() && stale {
            let roots = self.disk_roots();
            let found = tokio::task::spawn_blocking(move || {
                crate::disk::biggest(&roots, crate::disk::Budget::default())
            })
            .await
            .unwrap_or_default();
            self.disk.lock().unwrap().biggest = Some((Instant::now(), found));
        }
        let now = super::now_ms();
        if !self.disk.lock().unwrap().watch.observe(d.low(), now) {
            return;
        }
        let Some(d) = self.machine_disk() else { return };
        tracing::warn!(
            "{} has {} MiB free of {} MiB",
            d.path,
            d.free_mib,
            d.total_mib
        );
        let me = self.identity.public().to_string();
        let n = self.notice_now(
            format!("disk:{me}:{now}"),
            EventKind::DiskLow,
            self.name(),
            low_text(&d),
            format!("/h/{me}"),
        );
        self.notice(n, Audience::Owners);
    }
}

/// What the owner is told: how much is free, and where the space went.
pub fn low_text(d: &MachineDisk) -> String {
    let size = crate::resize::size64;
    let mut t = format!(
        "{} free of {} on the disk of {} (low below {}). New sandboxes are refused below {} free; running agents go on.",
        size(d.free_mib),
        size(d.total_mib),
        d.path,
        size(d.low_below_mib),
        size(d.floor_mib),
    );
    if !d.biggest.is_empty() {
        let list: Vec<String> = d
            .biggest
            .iter()
            .map(|b| format!("{} ({})", b.path, size(b.mib)))
            .collect();
        t.push_str(&format!(" Biggest folders: {}.", list.join(", ")));
    }
    t
}
