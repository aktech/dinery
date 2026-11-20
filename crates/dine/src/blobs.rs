//! The contents of the agent profile's files, one file per SHA-256 in a
//! folder beside the profile. A name is checked to be a SHA-256 before it
//! touches the disk, and contents are checked against their name before
//! they are kept.

use data_encoding::BASE64;
use dine_proto::profile::{CHUNK, FileRef, MAX_FILE, is_sha256};
use dine_proto::{Request, Response};
use std::collections::BTreeSet;
use std::io::{self, Read, Seek, Write};
use std::path::PathBuf;
use std::time::Duration;

/// Fetches one profile file's contents from a machine with `ProfileBlob`,
/// a chunk per request, and checks them against their name. `request`
/// sends one request on a new stream.
pub async fn download<F, Fut>(request: F, sha256: &str) -> anyhow::Result<Vec<u8>>
where
    F: FnMut(Request) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<Response>>,
{
    let ask = |sha256: String, offset| Request::ProfileBlob { sha256, offset };
    download_with(request, sha256, ask, MAX_FILE as u64).await
}

/// [`download`] with `ask` making each request, for files up to `max` bytes.
pub async fn download_with<F, Fut>(
    mut request: F,
    sha256: &str,
    ask: impl Fn(String, u64) -> Request,
    max: u64,
) -> anyhow::Result<Vec<u8>>
where
    F: FnMut(Request) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<Response>>,
{
    let mut out = Vec::new();
    loop {
        let req = ask(sha256.to_owned(), out.len() as u64);
        let (data, size) = match request(req).await? {
            Response::ProfileBlob { data, size } => (data, size),
            Response::Error { message } => anyhow::bail!(message),
            other => anyhow::bail!("unexpected reply {other:?}"),
        };
        let data = BASE64.decode(data.as_bytes())?;
        anyhow::ensure!(size <= max, "{sha256} is too large");
        anyhow::ensure!(
            !data.is_empty() || out.len() as u64 == size,
            "{sha256} ended early"
        );
        out.extend_from_slice(&data);
        anyhow::ensure!(out.len() as u64 <= size, "{sha256} ran past its size");
        if out.len() as u64 == size {
            break;
        }
    }
    anyhow::ensure!(
        FileRef::of(&out).sha256 == sha256,
        "the contents fetched as {sha256} do not match it"
    );
    Ok(out)
}

/// Sends `bytes` to a machine with `ProfileUpload`, a chunk per request,
/// and says how a `PutBlobs` change names them.
pub async fn upload<F, Fut>(mut request: F, bytes: &[u8]) -> anyhow::Result<FileRef>
where
    F: FnMut(Request) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<Response>>,
{
    let f = FileRef::of(bytes);
    let mut offset = 0;
    loop {
        let piece = &bytes[offset..(offset + CHUNK).min(bytes.len())];
        let req = Request::ProfileUpload {
            sha256: f.sha256.clone(),
            size: f.size,
            offset: offset as u64,
            data: BASE64.encode(piece),
        };
        match request(req).await? {
            Response::Ok => {}
            Response::Error { message } => anyhow::bail!(message),
            other => anyhow::bail!("unexpected reply {other:?}"),
        }
        offset += piece.len();
        if offset == bytes.len() {
            return Ok(f);
        }
    }
}

/// A size in whole megabytes (MiB), as people read it.
fn mb(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1024 * 1024))
}

pub struct Blobs {
    dir: PathBuf,
    max_file: u64,
    chunk: usize,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

impl Blobs {
    /// A store for the agent profile's files.
    pub fn new(dir: PathBuf) -> Blobs {
        Blobs::with_limits(dir, MAX_FILE as u64, CHUNK)
    }

    /// A store whose files are at most `max_file` bytes, uploaded in pieces
    /// of at most `chunk`.
    pub fn with_limits(dir: PathBuf, max_file: u64, chunk: usize) -> Blobs {
        Blobs {
            dir,
            max_file,
            chunk,
        }
    }

    fn path(&self, sha256: &str) -> io::Result<PathBuf> {
        if !is_sha256(sha256) {
            return Err(bad(format!("{sha256:?} is not a SHA-256")));
        }
        Ok(self.dir.join(sha256))
    }

    pub fn max_file(&self) -> u64 {
        self.max_file
    }

    pub fn has(&self, sha256: &str) -> bool {
        self.path(sha256).is_ok_and(|p| p.is_file())
    }

    /// Keeps `bytes` and says how the profile names them.
    pub fn put(&self, bytes: &[u8]) -> io::Result<FileRef> {
        let f = FileRef::of(bytes);
        let dest = self.path(&f.sha256)?;
        if !dest.is_file() {
            std::fs::create_dir_all(&self.dir)?;
            let tmp = self.dir.join(format!("put-{}", f.sha256));
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, &dest)?;
        }
        Ok(f)
    }

    pub fn get(&self, sha256: &str) -> io::Result<Vec<u8>> {
        std::fs::read(self.path(sha256)?)
    }

    /// Up to a piece's bytes from `offset`, and the whole size.
    pub fn chunk(&self, sha256: &str, offset: u64) -> io::Result<(Vec<u8>, u64)> {
        let mut f = std::fs::File::open(self.path(sha256)?)?;
        let size = f.metadata()?.len();
        f.seek(io::SeekFrom::Start(offset.min(size)))?;
        let mut out = Vec::new();
        f.take(self.chunk as u64).read_to_end(&mut out)?;
        Ok((out, size))
    }

    /// Adds one piece of an upload of `size` bytes named `sha256`. Pieces
    /// come in order; one at offset 0 starts again. Returns whether the
    /// contents are now kept, checked against their name.
    pub fn upload(&self, sha256: &str, size: u64, offset: u64, data: &[u8]) -> io::Result<bool> {
        let dest = self.path(sha256)?;
        if size > self.max_file {
            return Err(bad(format!(
                "the file is {}; this machine takes files up to {}",
                mb(size),
                mb(self.max_file)
            )));
        }
        if data.len() > self.chunk {
            return Err(bad("an upload piece is too large"));
        }
        if dest.is_file() {
            // Sent again: it is wanted now, so `prune` keeps it a while longer.
            std::fs::File::options()
                .write(true)
                .open(&dest)?
                .set_modified(std::time::SystemTime::now())?;
            return Ok(true);
        }
        std::fs::create_dir_all(&self.dir)?;
        let part = self.dir.join(format!("upload-{sha256}"));
        let have = match offset {
            0 => 0,
            _ => std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0),
        };
        if offset != have || offset + data.len() as u64 > size {
            return Err(bad(format!(
                "upload of {sha256} expected bytes from {have} of {size}"
            )));
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(offset == 0)
            .append(offset != 0)
            .open(&part)?;
        f.write_all(data)?;
        drop(f);
        if offset + (data.len() as u64) < size {
            return Ok(false);
        }
        let body = std::fs::read(&part)?;
        if FileRef::of(&body).sha256 != sha256 {
            std::fs::remove_file(&part)?;
            return Err(bad(format!(
                "the contents uploaded as {sha256} do not match it"
            )));
        }
        std::fs::rename(&part, &dest)?;
        Ok(true)
    }

    /// Removes what `keep` does not name, once older than `age`: a newer
    /// upload may be for a change still on its way.
    pub fn prune(&self, keep: &BTreeSet<String>, age: Duration) -> io::Result<()> {
        let entries = match std::fs::read_dir(&self.dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            other => other?,
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let named = name
                .strip_prefix("upload-")
                .or_else(|| name.strip_prefix("put-"))
                .unwrap_or(&name);
            if keep.contains(named) && named == name {
                continue;
            }
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().unwrap_or_default() >= age);
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Ok(())
    }
}

/// The agent profile's file contents: in the control plane's database, or
/// on a worker, the copies it fetched from the control plane, in memory
/// only. Uploads in progress are held in memory until whole.
pub struct ProfileBlobs {
    db: Option<std::sync::Arc<crate::state::Db>>,
    memory: std::sync::Mutex<std::collections::HashMap<String, (Vec<u8>, std::time::Instant)>>,
    uploads: std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>,
}

impl ProfileBlobs {
    pub fn on(db: std::sync::Arc<crate::state::Db>) -> ProfileBlobs {
        ProfileBlobs {
            db: Some(db),
            memory: Default::default(),
            uploads: Default::default(),
        }
    }

    pub fn in_memory() -> ProfileBlobs {
        ProfileBlobs {
            db: None,
            memory: Default::default(),
            uploads: Default::default(),
        }
    }

    pub fn max_file(&self) -> u64 {
        MAX_FILE as u64
    }

    pub fn has(&self, sha256: &str) -> bool {
        match &self.db {
            Some(db) => db.blob_has(sha256).unwrap_or(false),
            None => self.memory.lock().unwrap().contains_key(sha256),
        }
    }

    pub fn put(&self, bytes: &[u8]) -> io::Result<FileRef> {
        match &self.db {
            Some(db) => db.blob_put(bytes).map_err(io::Error::other),
            None => {
                let f = FileRef::of(bytes);
                self.memory.lock().unwrap().insert(
                    f.sha256.clone(),
                    (bytes.to_vec(), std::time::Instant::now()),
                );
                Ok(f)
            }
        }
    }

    pub fn get(&self, sha256: &str) -> io::Result<Vec<u8>> {
        let found = match &self.db {
            Some(db) => db.blob_get(sha256).map_err(io::Error::other)?,
            None => self
                .memory
                .lock()
                .unwrap()
                .get(sha256)
                .map(|(b, _)| b.clone()),
        };
        found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no file {sha256}")))
    }

    /// Up to a piece's bytes from `offset`, and the whole size.
    pub fn chunk(&self, sha256: &str, offset: u64) -> io::Result<(Vec<u8>, u64)> {
        let body = self.get(sha256)?;
        let size = body.len() as u64;
        let from = offset.min(size) as usize;
        let to = (from + CHUNK).min(body.len());
        Ok((body[from..to].to_vec(), size))
    }

    /// As [`Blobs::upload`].
    pub fn upload(&self, sha256: &str, size: u64, offset: u64, data: &[u8]) -> io::Result<bool> {
        if !is_sha256(sha256) {
            return Err(bad(format!("{sha256:?} is not a SHA-256")));
        }
        if size > MAX_FILE as u64 {
            return Err(bad(format!(
                "the file is {}; this machine takes files up to {}",
                mb(size),
                mb(MAX_FILE as u64)
            )));
        }
        if data.len() > CHUNK {
            return Err(bad("an upload piece is too large"));
        }
        if self.has(sha256) {
            // Sent again: it is wanted now, so `prune` keeps it a while longer.
            self.put(&self.get(sha256)?)?;
            return Ok(true);
        }
        let body = {
            let mut ups = self.uploads.lock().unwrap();
            let part = ups.entry(sha256.to_owned()).or_default();
            if offset == 0 {
                part.clear();
            }
            let have = part.len() as u64;
            if offset != have || offset + data.len() as u64 > size {
                return Err(bad(format!(
                    "upload of {sha256} expected bytes from {have} of {size}"
                )));
            }
            part.extend_from_slice(data);
            if (part.len() as u64) < size {
                return Ok(false);
            }
            ups.remove(sha256).unwrap_or_default()
        };
        if FileRef::of(&body).sha256 != sha256 {
            return Err(bad(format!(
                "the contents uploaded as {sha256} do not match it"
            )));
        }
        self.put(&body)?;
        Ok(true)
    }

    /// Removes what `keep` does not name, once older than `age`.
    pub fn prune(&self, keep: &BTreeSet<String>, age: Duration) -> io::Result<()> {
        match &self.db {
            Some(db) => db
                .blob_prune(keep, age.as_millis() as u64)
                .map_err(io::Error::other),
            None => {
                self.memory
                    .lock()
                    .unwrap()
                    .retain(|k, (_, at)| keep.contains(k) || at.elapsed() < age);
                Ok(())
            }
        }
    }
}
