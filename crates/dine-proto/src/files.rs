//! Files dropped into the app. dined keeps their contents by SHA-256 until
//! it writes them into a sandbox, under [`UPLOAD_DIR`], with a name made
//! safe by [`safe_name`].

use serde::{Deserialize, Serialize};

/// Where dropped files land in a sandbox.
pub const UPLOAD_DIR: &str = "/workspace/.dine/uploads";

/// One request's share of a file's contents, before base64.
pub const CHUNK: usize = 2 * 1024 * 1024;

/// The largest file dined takes unless `DINE_UPLOAD_MAX_MIB` says otherwise.
pub const DEFAULT_MAX_MIB: u64 = 50;

/// A file the app sent with `FileUpload`, as a request names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// What the person's file was called; only [`safe_name`] of it is used.
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

/// Longest name [`safe_name`] gives.
const MAX_NAME: usize = 100;

/// `raw` as a plain file name: its last path part only (so it never leaves
/// the upload folder), ASCII letters, digits, `.`, `_` and `-`, with no
/// leading dot or dash, at most 100 bytes, its extension kept. "file" when
/// nothing is left.
pub fn safe_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let (stem, ext) = split(last);
    let stem = clean(stem);
    let ext = ext.filter(|_| !stem.is_empty());
    let room = MAX_NAME - ext.map_or(0, |e| e.len() + 1);
    let stem = &stem[..stem.len().min(room)];
    let stem = stem.trim_end_matches(['-', '.']);
    match (stem, ext) {
        ("", _) => "file".into(),
        (s, Some(e)) => format!("{s}.{e}"),
        (s, None) => s.into(),
    }
}

/// A name and its extension, when it has one of up to 10 letters and digits.
fn split(name: &str) -> (&str, Option<&str>) {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && !ext.is_empty()
                && ext.len() <= 10
                && ext.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            (stem, Some(ext))
        }
        _ => (name, None),
    }
}

/// Every run of other characters (dashes too) becomes one `-`; no `-` or `.` at either end.
fn clean(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches(['-', '.']).to_owned()
}

/// Where each of `names` goes, uploaded together at `now_ms`: the time,
/// then the safe name, with `-2`, `-3` before the extension for a name
/// already taken in the batch.
pub fn upload_paths(names: &[&str], now_ms: u64) -> Vec<String> {
    let mut taken = std::collections::HashSet::new();
    names
        .iter()
        .map(|n| {
            let name = safe_name(n);
            let mut pick = name.clone();
            let mut k = 1;
            while !taken.insert(pick.clone()) {
                k += 1;
                pick = match split(&name) {
                    (stem, Some(ext)) => format!("{stem}-{k}.{ext}"),
                    (stem, None) => format!("{stem}-{k}"),
                };
            }
            format!("{UPLOAD_DIR}/{now_ms}-{pick}")
        })
        .collect()
}

/// The prompt with the files' paths after it, one a line.
pub fn with_files(prompt: Option<&str>, paths: &[String]) -> Option<String> {
    if paths.is_empty() {
        return prompt.map(str::to_owned);
    }
    let list = format!("Attached files:\n{}", paths.join("\n"));
    Some(match prompt.map(str::trim).filter(|p| !p.is_empty()) {
        Some(_) => format!("{}\n\n{list}", prompt.unwrap_or_default().trim_end()),
        None => list,
    })
}
