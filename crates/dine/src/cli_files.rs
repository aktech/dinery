//! `dine new --file PATH`: a file sent with a start, as New agent's
//! attachments are: uploaded to dined in `CHUNK` parts (`FileUpload`),
//! then named in the request by its SHA-256.

use dine::client::Client;
use dine::paths::Paths;
use dine_proto::files::{Attachment, CHUNK};
use dine_proto::{Request, Response};
use sha2::Digest;
use std::path::Path;

pub async fn upload(paths: &Paths, path: &Path) -> anyhow::Result<Attachment> {
    let body = std::fs::read(path).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let sha256 = data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(&body));
    let size = body.len() as u64;
    let mut offset = 0;
    // An empty file is one empty part.
    for part in body.chunks(CHUNK).chain(body.is_empty().then_some(&[][..])) {
        let req = Request::FileUpload {
            sha256: sha256.clone(),
            size,
            offset,
            data: data_encoding::BASE64.encode(part),
        };
        match Client::connect(&paths.socket).await?.request(&req).await? {
            Response::Ok => {}
            Response::Error { message } => anyhow::bail!("{}: {message}", path.display()),
            other => anyhow::bail!("unexpected reply {other:?}"),
        }
        offset += part.len() as u64;
    }
    let name = path
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
    Ok(Attachment { name, sha256, size })
}
