//! The images a document refers to beside it, which `dine artifact
//! publish` brings along: Markdown's `![](path)` (and reference
//! definitions), HTML's `<img src>`. A reference is read as dined and the
//! app read it (`dine_proto::artifacts::local_ref`), so what is sent is
//! exactly what they look up. One that leaves the document's folder, by
//! `..` or a symlink, is refused.

use dine_proto::artifacts::{Ref, image_media, local_ref};
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Images {
    /// Each image once, in the order the document first names it: its
    /// path as the document names it, where it is, and its size.
    pub found: Vec<(String, PathBuf, u64)>,
    /// Images it names that are not there (or not plain files).
    pub missing: Vec<String>,
}

/// How much of a document is scanned at a time, and how much of the end of
/// one window is scanned again with the next, so a reference across the
/// edge is still seen.
const WINDOW: usize = 8 << 20;
const OVERLAP: usize = 4096;

pub fn images_of(doc: &Path) -> Result<Images, String> {
    let ext = doc
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let html = match ext.as_deref() {
        Some("html" | "htm") => true,
        Some("md" | "markdown" | "txt") => false,
        _ => {
            return Ok(Images {
                found: vec![],
                missing: vec![],
            });
        }
    };
    let reading = |e: std::io::Error| format!("reading {}: {e}", doc.display());
    let mut f = std::fs::File::open(doc).map_err(reading)?;
    let mut refs: Vec<String> = Vec::new();
    let mut window: Vec<u8> = Vec::new();
    loop {
        let keep = window.len().min(OVERLAP);
        window.drain(..window.len() - keep);
        let n = (&mut f)
            .take(WINDOW as u64)
            .read_to_end(&mut window)
            .map_err(reading)?;
        let text = String::from_utf8_lossy(&window);
        let found = if html {
            html_refs(&text)
        } else {
            markdown_refs(&text)
        };
        for r in found {
            if !refs.contains(&r) {
                refs.push(r);
            }
        }
        if n == 0 {
            break;
        }
    }
    let folder = doc
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = folder.canonicalize().map_err(reading)?;
    let mut out = Images {
        found: vec![],
        missing: vec![],
    };
    for raw in refs {
        let path = match local_ref(&raw) {
            Ref::File(p) => p,
            Ref::Escapes => return Err(outside(&raw)),
            Ref::NotLocal => continue,
        };
        if image_media(&path).is_none() || out.found.iter().any(|(p, ..)| *p == path) {
            continue;
        }
        let at = folder.join(&path);
        let Ok(real) = at.canonicalize() else {
            out.missing.push(raw);
            continue;
        };
        if !real.starts_with(&root) {
            return Err(outside(&raw));
        }
        match std::fs::metadata(&real) {
            // A name dined could not read back the same way is not sent.
            Ok(m) if m.is_file() && local_ref(&path) == Ref::File(path.clone()) => {
                out.found.push((path, real, m.len()))
            }
            _ => out.missing.push(raw),
        }
    }
    Ok(out)
}

fn outside(raw: &str) -> String {
    format!(
        "{raw} is outside the document's folder; put the images it shows in its folder or below it"
    )
}

/// Every link target in Markdown: after `](`, and in reference
/// definitions (`[name]: target`). Those that are not images are dropped later.
fn markdown_refs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in text.match_indices("](") {
        out.extend(target(&text[i + 2..]));
    }
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with('[')
            && let Some(end) = l.find("]:")
        {
            out.extend(target(&l[end + 2..]));
        }
    }
    out
}

/// A Markdown link destination at the start of `s`: `<...>`, or up to
/// white space or `)`.
fn target(s: &str) -> Option<String> {
    let s = s.trim_start_matches([' ', '\t']);
    let t = match s.strip_prefix('<') {
        Some(rest) => &rest[..rest.find(['>', '\n'])?],
        None => {
            &s[..s
                .find(|c: char| c.is_whitespace() || c == ')')
                .unwrap_or(s.len())]
        }
    };
    (!t.is_empty()).then(|| t.to_owned())
}

/// Every `src` of an `<img>` in HTML, with the entities an address may
/// carry decoded.
fn html_refs(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    for (start, _) in lower.match_indices("<img") {
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &lower[start + 4..end];
        let mut from = 0;
        while let Some(i) = tag[from..].find("src") {
            let at = from + i;
            from = at + 3;
            let before = tag[..at].chars().last();
            if !before.is_some_and(|c| c.is_whitespace() || c == '/') {
                continue;
            }
            let rest = tag[at + 3..].trim_start();
            let Some(rest) = rest.strip_prefix('=') else {
                continue;
            };
            let rest = rest.trim_start();
            // The same span of the original text: lowercasing ASCII keeps offsets.
            let offset = start + 4 + (tag.len() - rest.len());
            let orig = &text[offset..end];
            let value = match orig.chars().next() {
                Some(q @ ('"' | '\'')) => orig[1..].split(q).next().unwrap_or(""),
                _ => orig.split(|c: char| c.is_whitespace()).next().unwrap_or(""),
            };
            out.push(unescape(value));
            break;
        }
    }
    out
}

fn unescape(s: &str) -> String {
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(s.to_owned(), |s, (e, c)| s.replace(e, c))
}
