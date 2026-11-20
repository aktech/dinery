//! Files dropped into the app: kept here by SHA-256 once uploaded, then
//! written into a sandbox under `files::UPLOAD_DIR` with a safe name.

use super::Daemon;
use crate::blobs::{Blobs, download_with};
use crate::client::Client;
use crate::net;
use crate::sandbox::{As, Backend};
use crate::wire::write_frame;
use data_encoding::BASE64;
use dine_proto::files::{Attachment, CHUNK, DEFAULT_MAX_MIB, UPLOAD_DIR, upload_paths};
use dine_proto::{MachineInfo, Request, Response, WorkspaceId};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Files no schedule names are dropped once this old: long enough to place
/// what was just uploaded, or retry.
const KEEP_UNNAMED: Duration = Duration::from_secs(3600);

/// Most files one request or schedule may carry.
pub(super) const MAX_FILES: usize = 20;

/// The store for dropped files, sized by `DINE_UPLOAD_MAX_MIB`.
pub(super) fn store(dir: PathBuf) -> Blobs {
    let mib = match std::env::var("DINE_UPLOAD_MAX_MIB") {
        Err(_) => DEFAULT_MAX_MIB,
        Ok(v) => v.trim().parse().unwrap_or_else(|_| {
            tracing::error!("DINE_UPLOAD_MAX_MIB takes a whole number of MiB, not {v:?}; using {DEFAULT_MAX_MIB}");
            DEFAULT_MAX_MIB
        }),
    };
    Blobs::with_limits(dir, mib * 1024 * 1024, CHUNK)
}

impl Daemon {
    pub(super) fn file_upload(
        &self,
        sha256: &str,
        size: u64,
        offset: u64,
        data: &str,
    ) -> anyhow::Result<Response> {
        if offset == 0 {
            self.prune_files();
        }
        let data = BASE64.decode(data.as_bytes())?;
        self.files.upload(sha256, size, offset, &data)?;
        Ok(Response::Ok)
    }

    /// `FileUploadStream`: `Ok`, then `size` raw bytes into the store, then
    /// `Ok` once kept (the store checks the SHA-256) or `Error`.
    pub(crate) async fn file_upload_stream(
        &self,
        mut s: impl crate::client::Stream,
        sha256: &str,
        size: u64,
    ) -> anyhow::Result<()> {
        use tokio::io::AsyncReadExt;
        self.prune_files();
        // The first, empty piece checks the name and the size before any byte comes.
        let mut done = match self.files.upload(sha256, size, 0, &[]) {
            Ok(done) => done,
            Err(e) => {
                let message = format!("{e:#}");
                return write_frame(&mut s, &Response::Error { message }).await;
            }
        };
        write_frame(&mut s, &Response::Ok).await?;
        let mut offset = 0u64;
        let mut buf = vec![0u8; CHUNK];
        let mut failed = None;
        while offset < size {
            let want = (size - offset).min(CHUNK as u64) as usize;
            s.read_exact(&mut buf[..want]).await?;
            // Already kept, or failed: the rest is read and dropped.
            if !done && failed.is_none() {
                match self.files.upload(sha256, size, offset, &buf[..want]) {
                    Ok(d) => done = d,
                    Err(e) => failed = Some(format!("{e:#}")),
                }
            }
            offset += want as u64;
        }
        let r = match (failed, done) {
            (Some(message), _) => Response::Error { message },
            (None, true) => Response::Ok,
            (None, false) => Response::Error {
                message: "the upload ended early".into(),
            },
        };
        write_frame(&mut s, &r).await
    }

    pub(super) fn file_blob(&self, sha256: &str, offset: u64) -> anyhow::Result<Response> {
        let (data, size) = self.files.chunk(sha256, offset)?;
        Ok(Response::ProfileBlob {
            data: BASE64.encode(&data),
            size,
        })
    }

    /// Refuses files that were not uploaded here, or too many.
    pub(super) fn check_files(&self, files: &[Attachment]) -> anyhow::Result<()> {
        anyhow::ensure!(
            files.len() <= MAX_FILES,
            "at most {MAX_FILES} files at once"
        );
        if let Some(f) = files.iter().find(|f| !self.files.has(&f.sha256)) {
            anyhow::bail!("{} was not uploaded to this machine; send it again", f.name);
        }
        Ok(())
    }

    /// `FilePlace`: writes uploaded files into a running sandbox.
    pub(super) async fn file_place(
        &self,
        id: &WorkspaceId,
        files: &[Attachment],
    ) -> anyhow::Result<Response> {
        let paths = self.place_files(id, files).await?;
        Ok(Response::Placed { paths })
    }

    /// Writes `files` into the running sandbox `id` and says where.
    pub(super) async fn place_files(
        &self,
        id: &WorkspaceId,
        files: &[Attachment],
    ) -> anyhow::Result<Vec<String>> {
        self.check_files(files)?;
        let w = self.require(id)?;
        anyhow::ensure!(
            w.state == dine_proto::SandboxState::Running,
            "the sandbox is not running"
        );
        let msb = self.msb_for(&w)?;
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        let paths = upload_paths(&names, super::now_ms());
        self.write_files(&msb, &id.sandbox_name(), files, &paths)
            .await?;
        Ok(paths)
    }

    /// Writes each file at its path in the sandbox, as the agent's user.
    /// An existing file is never replaced: the write fails instead.
    pub(super) async fn write_files(
        &self,
        msb: &Backend,
        sandbox: &str,
        files: &[Attachment],
        paths: &[String],
    ) -> anyhow::Result<()> {
        for (f, path) in files.iter().zip(paths) {
            let body = self.files.get(&f.sha256)?;
            msb.exec_input(
                sandbox,
                As::Agent,
                &[
                    "sh",
                    "-c",
                    r#"mkdir -p "$1" && set -C && cat > "$2""#,
                    "sh",
                    UPLOAD_DIR,
                    path,
                ],
                &body,
            )
            .await
            .map_err(|e| anyhow::anyhow!("writing {} into the sandbox: {e:#}", f.name))?;
        }
        Ok(())
    }

    /// Writes the files a new sandbox still lacks, each saved as placed
    /// once written. A path that already holds a file is this upload's own,
    /// left by a write a restart cut short, so it is written again.
    pub(super) async fn place_unplaced(
        &self,
        msb: &Backend,
        id: &WorkspaceId,
        progress: impl Fn(&str),
    ) -> anyhow::Result<()> {
        let w = self.require(id)?;
        let name = id.sandbox_name();
        for (f, path) in &w.unplaced {
            self.accepting()?;
            progress("adding the files");
            msb.exec(&name, As::Agent, &["rm", "-f", "--", path])
                .await?;
            self.write_files(
                msb,
                &name,
                std::slice::from_ref(f),
                std::slice::from_ref(path),
            )
            .await?;
            self.update(id, |w| w.unplaced.retain(|(_, p)| p != path));
        }
        Ok(())
    }

    /// Fetches the files this machine lacks from the fleet's other
    /// machines, for a schedule saved elsewhere.
    pub(super) async fn fetch_files(self: &Arc<Self>, files: &[Attachment]) -> anyhow::Result<()> {
        let lacking: Vec<&Attachment> = files
            .iter()
            .filter(|f| !self.files.has(&f.sha256))
            .collect();
        if lacking.is_empty() {
            return Ok(());
        }
        let others = self.other_machines();
        for f in lacking {
            let mut got = false;
            for m in &others {
                match self.fetch_file(m, &f.sha256).await {
                    Ok(()) => {
                        got = true;
                        break;
                    }
                    Err(e) => tracing::debug!("fetching {} from {}: {e:#}", f.sha256, m.name),
                }
            }
            anyhow::ensure!(got, "no machine of the fleet has {} now", f.name);
        }
        Ok(())
    }

    async fn fetch_file(&self, m: &MachineInfo, sha256: &str) -> anyhow::Result<()> {
        let conn =
            tokio::time::timeout(Duration::from_secs(15), self.dial(m, net::FLEET_ALPN)).await??;
        let request = |req: Request| {
            let conn = conn.clone();
            async move {
                Client::from_stream(net::open_stream(&conn).await?)
                    .request(&req)
                    .await
            }
        };
        let ask = |sha256, offset| Request::FileBlob { sha256, offset };
        let body = download_with(request, sha256, ask, self.files.max_file()).await;
        conn.close(0u32.into(), b"fetched");
        self.files.put(&body?)?;
        Ok(())
    }

    /// Drops uploads that no schedule names, once an hour old.
    fn prune_files(&self) {
        let named: BTreeSet<String> = self
            .schedules
            .lock()
            .unwrap()
            .schedules
            .iter()
            .filter(|s| !s.deleted)
            .flat_map(|s| s.files.iter().map(|f| f.sha256.clone()))
            .collect();
        if let Err(e) = self.files.prune(&named, KEEP_UNNAMED) {
            tracing::warn!("removing old uploads: {e}");
        }
    }
}
