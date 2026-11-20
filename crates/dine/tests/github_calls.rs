//! Every call dine makes to GitHub's API with a person's token counts
//! against their hourly limit, so all of them go through one module,
//! `github_api`, which counts, caches and holds them. This fails when code
//! anywhere else in dine (dined, the CLI, the web app) names GitHub's API.

use std::path::{Path, PathBuf};

/// The one module that may call GitHub's API, and `github_app`, whose calls
/// are made as the GitHub App (its own key, its own limit), never with a
/// person's token.
const ALLOWED: &[&str] = &[
    "crates/dine/src/github_api.rs",
    "crates/dine/src/github_app.rs",
];

/// What only a call to GitHub's API needs: its address, its GraphQL
/// endpoint, or the test override of its address.
const NEEDLES: &[&str] = &[
    "https://api.github.com",
    "github_app::api(",
    "DINE_GITHUB_API",
];

fn files(dir: &Path, ext: &[&str], out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if !matches!(name.as_str(), "node_modules" | "dist" | "target") {
                files(&p, ext, out);
            }
        } else if ext.iter().any(|x| name.ends_with(x)) {
            out.push(p);
        }
    }
}

#[test]
fn only_the_github_client_calls_githubs_api() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = Vec::new();
    // dine-proto and dine-web have no HTTP client to call anything with;
    // the update setting's default address in dine-proto is only a name.
    files(&root.join("crates/dine/src"), &[".rs"], &mut all);
    let mut web = Vec::new();
    files(&root.join("web/src"), &[".ts", ".tsx"], &mut web);
    // The demo's stand-in answers and tests never reach GitHub.
    web.retain(|p| {
        let n = p.file_name().unwrap().to_string_lossy();
        !n.starts_with("demo") && !n.contains(".test.")
    });
    all.extend(web);
    let mut found = Vec::new();
    for p in &all {
        let rel = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if ALLOWED.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(p).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with('*') {
                continue;
            }
            if NEEDLES.iter().any(|n| line.contains(n)) {
                found.push(format!("{rel}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "GitHub's API is called outside crate::github_api; route these through it:\n{}",
        found.join("\n")
    );
}
