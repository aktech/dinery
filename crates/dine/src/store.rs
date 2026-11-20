//! One JSON file per workspace, written by atomic rename.

use crate::model::Workspace;
use dine_proto::WorkspaceId;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: PathBuf) -> anyhow::Result<Store> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        Ok(Store { dir })
    }

    pub fn load_all(&self) -> anyhow::Result<Vec<Workspace>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                match std::fs::read(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|b| Ok(serde_json::from_slice(&b)?))
                {
                    Ok(w) => out.push(w),
                    Err(e) => tracing::warn!("skipping unreadable {}: {e}", path.display()),
                }
            }
        }
        Ok(out)
    }

    pub fn save(&self, w: &Workspace) -> anyhow::Result<()> {
        Ok(crate::fsutil::write_private(
            &self.path(&w.id),
            &serde_json::to_vec_pretty(w)?,
        )?)
    }

    pub fn remove(&self, id: &WorkspaceId) -> anyhow::Result<()> {
        match std::fs::remove_file(self.path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn path(&self, id: &WorkspaceId) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
}
