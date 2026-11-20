//! `dine app`: serves the web app from the binary on a loopback address.
//! A loopback origin is a secure context, so the service worker and the
//! wasm iroh client work without TLS.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

/// The policy the app's page declares in its own <meta> (web/public/index.html),
/// so the page and this server cannot drift apart, plus frame-ancestors,
/// which only a header can carry.
pub fn csp() -> &'static str {
    static CSP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let html = include_str!("../../../web/public/index.html");
        let meta = html
            .split(r#"http-equiv="Content-Security-Policy" content=""#)
            .nth(1)
            .and_then(|s| s.split('"').next())
            .expect("web/public/index.html declares its Content-Security-Policy");
        format!("{meta}; frame-ancestors 'none'")
    });
    &CSP
}

/// `dine web-export`: writes the web app this binary serves into `dir`,
/// with `SHA256SUMS` of every file beside it (the format `sha256sum -c` and
/// `shasum -a 256 -c` read). The iPhone app bundles it (docs/ios.md).
pub fn export(dir: &std::path::Path) -> anyhow::Result<usize> {
    export_files(FILES, dir)
}

fn export_files(files: &[(&str, &[u8])], dir: &std::path::Path) -> anyhow::Result<usize> {
    use sha2::Digest;
    anyhow::ensure!(!files.is_empty(), "this dine was built without the web app");
    if let Ok(mut entries) = std::fs::read_dir(dir) {
        anyhow::ensure!(
            entries.next().is_none(),
            "{} is not empty; export into a new or empty directory",
            dir.display()
        );
    }
    let mut sums = String::new();
    for (rel, bytes) in files {
        let path = std::path::Path::new(rel);
        anyhow::ensure!(
            *rel != "SHA256SUMS"
                && path
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_))),
            "unexpected file name in the bundled web app: {rel}"
        );
        let dest = dir.join(path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, bytes)?;
        let sum = data_encoding::HEXLOWER.encode(&sha2::Sha256::digest(bytes));
        sums.push_str(&format!("{sum}  {rel}\n"));
    }
    std::fs::write(dir.join("SHA256SUMS"), sums)?;
    Ok(files.len())
}

/// Whether this binary carries the web app (scripts/build-web.sh before the build).
pub fn built_in() -> bool {
    !FILES.is_empty()
}

pub fn asset(path: &str) -> Option<&'static [u8]> {
    let path = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    let path = if path.is_empty() || is_app_route(path) {
        "index.html"
    } else {
        path
    };
    FILES.iter().find(|(p, _)| *p == path).map(|(_, b)| *b)
}

/// The addresses the app gives its screens (/a/<machine>/<agent>, /r/<repo>,
/// /h/<machine>, /needs, /profile, /new, /pair, /settings/<section>, /workflows/<id>, /artifacts/<id>, /connectors/callback, /preview-auth): the server answers
/// them with the app so a reload or a pasted link opens the same screen.
fn is_app_route(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("");
    match first {
        "a" | "r" | "h" => path.contains('/'),
        // /pair: a new device's link from "Add a device" (docs/pairing.md).
        "needs" | "profile" | "new" | "pair" => !path.contains('/'),
        // /settings and each section, /settings/<section>.
        "settings" => path.split('/').count() <= 2,
        // /workflows, a workflow, its editor and its runs.
        "workflows" => path.split('/').count() <= 4,
        // Published documents, and each one.
        "artifacts" => path.split('/').count() <= 2,
        // Where a provider sends the browser back after connecting an account.
        "connectors" => path == "connectors/callback",
        // Where a preview's plain address sends a browser to sign in.
        "preview-auth" => path == "preview-auth",
        _ => false,
    }
}

/// Files under assets/ carry their content's hash in their names (web/build.mjs)
/// and are kept for good. Everything else, the page above all, is fetched
/// again each time, so a reload always gets the build being served.
fn cache_control(path: &str) -> &'static str {
    if path.starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    }
}

/// The web bundle this binary carries (web_bundle.rs), which dined reports to the app.
pub fn web_bundle() -> &'static str {
    WEB_BUNDLE
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("webmanifest") => "application/manifest+json",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// What `dine app` adds to config.json besides the preview origin: the
/// fleet's machines, from the local dined.
pub type FleetConfig = serde_json::Map<String, serde_json::Value>;

/// Serves the app on `port` and the preview origin on `port + 1`. The two
/// origins differ, so a previewed page cannot read the app's storage.
/// `preview_origin` points the app at previews hosted elsewhere instead.
pub async fn serve(
    port: u16,
    preview_origin: Option<String>,
    fleet: FleetConfig,
) -> anyhow::Result<()> {
    if FILES.is_empty() {
        anyhow::bail!(
            "this dine binary was built without the web app; run scripts/build-web.sh and rebuild"
        );
    }
    let app = TcpListener::bind(("127.0.0.1", port)).await?;
    let preview = TcpListener::bind(("127.0.0.1", port + 1)).await?;
    println!(
        "dine app: http://127.0.0.1:{port}/  (previews open on port {})",
        port + 1
    );
    let config = std::sync::Arc::new((preview_origin, fleet));
    tokio::spawn(accept(preview, port + 1, config.clone()));
    accept(app, port + 1, config).await
}

type Config = std::sync::Arc<(Option<String>, FleetConfig)>;

async fn accept(listener: TcpListener, preview_port: u16, config: Config) -> anyhow::Result<()> {
    loop {
        let (conn, _) = listener.accept().await?;
        let config = config.clone();
        tokio::spawn(async move {
            let _ = respond(conn, |host| {
                let (origin, fleet) = &*config;
                // The preview origin is the same host name on the next port.
                let origin = origin
                    .clone()
                    .unwrap_or_else(|| format!("http://{host}:{preview_port}"));
                let mut json = fleet.clone();
                json.insert("previewOrigin".into(), origin.into());
                json
            })
            .await;
        });
    }
}

/// Answers one request with a file of the app or `config.json`, which
/// `config` makes from the request's host name. Nothing else is served.
pub(crate) async fn respond(
    mut conn: TcpStream,
    config: impl FnOnce(&str) -> FleetConfig,
) -> anyhow::Result<()> {
    let mut buf = vec![0u8; 8192];
    let n = conn.read(&mut buf).await?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let mut parts = head.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let host = head
        .lines()
        .find_map(|l| {
            l.strip_prefix("Host: ")
                .or_else(|| l.strip_prefix("host: "))
        })
        .map(|h| {
            h.rsplit_once(':')
                .map_or(h, |(name, _)| name)
                .trim()
                .to_owned()
        })
        .filter(|h| {
            h.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        })
        .unwrap_or_else(|| "127.0.0.1".into());
    let config = serde_json::Value::Object(config(&host)).to_string();
    let dynamic = (path == "/config.json").then(|| config.as_bytes().to_vec());
    let found = dynamic.as_deref().or_else(|| asset(path));
    let (status, body, ctype) = match (method, found) {
        ("GET" | "HEAD", Some(b)) => {
            let bare = path.split(['?', '#']).next().unwrap_or("");
            let name = if path == "/"
                || path.starts_with("/?")
                || path.starts_with("/#")
                || is_app_route(bare.trim_start_matches('/'))
            {
                "index.html"
            } else {
                path
            };
            ("200 OK", b, content_type(name))
        }
        ("GET" | "HEAD", None) => ("404 Not Found", &b"not found"[..], "text/plain"),
        _ => (
            "405 Method Not Allowed",
            &b"method not allowed"[..],
            "text/plain",
        ),
    };
    let cache = cache_control(path);
    let header = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\ncache-control: {cache}\r\ncontent-security-policy: {}\r\nx-content-type-options: nosniff\r\nreferrer-policy: no-referrer\r\ncross-origin-opener-policy: same-origin\r\nconnection: close\r\n\r\n",
        body.len(),
        csp()
    );
    conn.write_all(header.as_bytes()).await?;
    if method != "HEAD" {
        conn.write_all(body).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{cache_control, export_files, is_app_route};

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("dine-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn export_writes_every_file_and_their_checksums() {
        let dir = scratch("ok");
        let files: &[(&str, &[u8])] = &[
            ("index.html", b"<!doctype html>"),
            ("assets/dine_web_bg-0123456789ab.wasm", b"\0asm\x01\0\0\0"),
        ];
        assert_eq!(export_files(files, &dir).unwrap(), 2);
        assert_eq!(
            std::fs::read(dir.join("index.html")).unwrap(),
            b"<!doctype html>"
        );
        assert_eq!(
            std::fs::read(dir.join("assets/dine_web_bg-0123456789ab.wasm")).unwrap(),
            b"\0asm\x01\0\0\0"
        );
        // The format `sha256sum -c` and `shasum -a 256 -c` read.
        assert_eq!(
            std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap(),
            "fe26c59e91ac8de694b2531dc3bdc1b7faf471d3d7e4e00870af60f5f22897cb  index.html\n\
             93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476  assets/dine_web_bg-0123456789ab.wasm\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_refuses_a_directory_with_files_in_it() {
        let dir = scratch("full");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.js"), b"x").unwrap();
        let err = export_files(&[("index.html", b"x")], &dir).unwrap_err();
        assert!(err.to_string().contains("not empty"), "{err}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_refuses_a_binary_built_without_the_web_app() {
        let dir = scratch("none");
        let err = export_files(&[], &dir).unwrap_err();
        assert!(err.to_string().contains("without the web app"), "{err}");
        assert!(!dir.exists());
    }

    #[test]
    fn only_files_named_by_their_content_are_kept() {
        // Their names change with their content, so a kept copy is never stale.
        assert_eq!(
            cache_control("/assets/app-AB12CD34.js"),
            "public, max-age=31536000, immutable"
        );
        // Everything else is asked for again each time: the page names this
        // build's files, and the rest keep their names across builds.
        for p in [
            "/",
            "/?demo=agents",
            "/index.html",
            "/settings/connectors",
            "/sw.js",
            "/__dine-sw.js",
            "/config.json",
            "/manifest.webmanifest",
            "/brand/favicon.svg",
        ] {
            assert_eq!(cache_control(p), "no-cache", "{p}");
        }
    }

    #[test]
    fn workflows_pages_are_the_apps_own() {
        for p in [
            "workflows",
            "workflows/new",
            "workflows/inbox-triage",
            "workflows/inbox-triage/edit",
            "workflows/inbox-triage/runs/r1",
        ] {
            assert!(is_app_route(p), "{p}");
        }
        assert!(!is_app_route("workflows/a/b/c/d"));
    }

    #[test]
    fn artifacts_and_each_document_are_the_apps_own_pages() {
        assert!(is_app_route("artifacts"));
        assert!(is_app_route("artifacts/0123456789abcdef"));
        assert!(!is_app_route("artifacts/a/b"));
    }

    #[test]
    fn a_link_to_sign_in_a_new_device_is_the_apps_own_page() {
        // "Add a device" shows /pair#t=...&m=... as a QR code (docs/pairing.md).
        assert!(is_app_route("pair"));
        assert!(!is_app_route("pair/x"));
    }

    #[test]
    fn signing_in_to_a_preview_is_the_apps_own_page() {
        // A preview's plain address sends a browser here (docs/previews.md).
        assert!(is_app_route("preview-auth"));
        assert!(!is_app_route("preview-auth/x"));
    }

    #[test]
    fn the_oauth_callback_is_the_apps_own_page() {
        // A provider sends the browser back here with a full page load.
        assert!(is_app_route("connectors/callback"));
        assert!(!is_app_route("connectors"));
        assert!(!is_app_route("connectors/callback/x"));
    }
}
