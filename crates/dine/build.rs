//! Embeds web/dist so `dine app` serves the web app with no other files.
use std::fmt::Write;
use std::path::{Path, PathBuf};

#[path = "src/web_bundle.rs"]
mod web_bundle;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    println!("cargo::rerun-if-changed={}", dist.display());
    // The build's identity for self-update (`update::this_build`), set by CI.
    println!("cargo::rerun-if-env-changed=DINE_BUILD_COMMIT");
    println!("cargo::rerun-if-env-changed=DINE_BUILD_SERIAL");
    let mut files = Vec::new();
    collect(&dist, &dist, &mut files);
    files.sort();
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        println!("cargo::rerun-if-changed={}", abs.display());
        writeln!(
            out,
            "    ({rel:?}, include_bytes!({:?})),",
            abs.display().to_string()
        )
        .unwrap();
    }
    out.push_str("];\n");
    // The bundle the app's page loads, which dined reports to the app.
    let page = std::fs::read_to_string(dist.join("index.html")).unwrap_or_default();
    writeln!(
        out,
        "pub static WEB_BUNDLE: &str = {:?};",
        web_bundle::bundle_of(&page)
    )
    .unwrap();
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("web_assets.rs");
    std::fs::write(dest, out).unwrap();
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(root, &p, out);
        } else {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
}
