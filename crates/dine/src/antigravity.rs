//! Google Antigravity (`agy`) signed in with a person's Google account.
//!
//! agy signs in as Google's own installed-app OAuth client, whose secret is
//! in the agy binary (docs/agents.md, Google Antigravity). dine does not
//! ship that secret: the control plane takes it from the agy release
//! archive dine pins by SHA-512, choosing among the secrets in the binary
//! the one whose SHA-256 is `SECRET_SHA256`.

use sha2::{Digest, Sha256, Sha512};
use std::path::Path;

/// agy's own client (1.5.9 to 1.5.21 at least).
pub const CLIENT_ID: &str =
    "1071006060591-tmhssin2h21lcre235vtolojh4g403ep.apps.googleusercontent.com";
/// The SHA-256 (hex) of that client's secret, as agy 1.5.9 sends it.
pub const SECRET_SHA256: &str = "1d2f041093fd95aa8995a038c711d50a7960da09a505381c09a745d6ad0ecc60";
/// Google's page that shows the code to paste: the only redirect the client takes.
pub const REDIRECT_URI: &str = "https://antigravity.google/oauth-callback";

const PREFIX: &[u8] = b"GOCSPX-";
/// Google's installed-app secrets: the prefix and 28 more characters.
const SECRET_LEN: usize = 35;

/// The secret in `binary` whose SHA-256 is `sha256` (hex).
pub fn secret_in(binary: &[u8], sha256: &str) -> Option<String> {
    let mut at = 0;
    while let Some(i) = find(&binary[at..], PREFIX) {
        let start = at + i;
        let end = start + SECRET_LEN;
        if let Some(s) = binary.get(start..end)
            && s.iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
            && data_encoding::HEXLOWER.encode(&Sha256::digest(s)) == sha256
        {
            return std::str::from_utf8(s).ok().map(str::to_owned);
        }
        at = start + 1;
    }
    None
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The secret in file `inner` of gzipped tar `archive` (already checked
/// against its pinned SHA-512 by the caller), with the system's `tar`.
pub fn secret_from_archive(archive: &Path, inner: &str, sha256: &str) -> anyhow::Result<String> {
    let out = std::process::Command::new("tar")
        .arg("-xzOf")
        .arg(archive)
        .arg(inner)
        .output()
        .map_err(|e| anyhow::anyhow!("running tar on the agy archive: {e}"))?;
    if !out.status.success() {
        anyhow::bail!(
            "tar could not read {inner} from the agy archive: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    secret_in(&out.stdout, sha256)
        .ok_or_else(|| anyhow::anyhow!("no client secret with the pinned hash in the agy binary"))
}

/// Where the archive comes from and what it must hash to.
pub struct Archive {
    pub url: &'static str,
    /// SHA-512, hex.
    pub sha512: String,
    /// The binary's path inside it.
    pub inner: &'static str,
    /// The SHA-256 of the client secret to take.
    pub secret_sha256: String,
    /// A copy already on this machine (`DINE_AGY_ARCHIVE`), for a machine
    /// that cannot reach Google's storage; checked against `sha512` all the same.
    pub local: Option<std::path::PathBuf>,
}

impl Archive {
    /// agy's archive as the `antigravity` preset pins it.
    pub fn pinned() -> anyhow::Result<Archive> {
        let p = crate::presets::find("antigravity")
            .ok_or_else(|| anyhow::anyhow!("no antigravity preset"))?;
        // The x86_64 build on every machine: its binary is only read here,
        // never run, and the secret check below is for that build.
        let Some(crate::presets::Asset {
            url,
            digest: crate::presets::Digest::Sha512(sha512),
            path,
        }) = p
            .install
            .package()
            .source
            .asset(crate::sandbox::Arch::X86_64)
            .copied()
        else {
            anyhow::bail!("the antigravity preset is not an archive pinned by SHA-512");
        };
        let mut a = Archive {
            url,
            sha512: sha512.to_owned(),
            inner: path,
            secret_sha256: SECRET_SHA256.to_owned(),
            local: std::env::var_os("DINE_AGY_ARCHIVE").map(Into::into),
        };
        // Tests stand in an archive of their own: debug builds only.
        if cfg!(debug_assertions)
            && let Ok(pins) = std::env::var("DINE_TEST_AGY_PINS")
            && let Some((archive, secret)) = pins.split_once(':')
        {
            a.sha512 = archive.to_owned();
            a.secret_sha256 = secret.to_owned();
        }
        Ok(a)
    }
}

/// The largest archive dine fetches.
const MAX_ARCHIVE: u64 = 512 << 20;

/// The client secret from `a`: the archive read from its local copy or
/// fetched, checked against its pinned SHA-512, its binary scanned as data
/// (never run).
pub async fn secret(a: &Archive) -> anyhow::Result<String> {
    let (path, temporary) = match &a.local {
        Some(p) => (p.clone(), false),
        None => (fetch(a.url).await?, true),
    };
    let checked = (|| {
        let bytes = std::fs::read(&path)
            .map_err(|e| anyhow::anyhow!("reading the agy archive {}: {e}", path.display()))?;
        let got = data_encoding::HEXLOWER.encode(&Sha512::digest(&bytes));
        if got != a.sha512 {
            anyhow::bail!(
                "the agy archive's SHA-512 is {got}, not the pinned {}",
                a.sha512
            );
        }
        secret_from_archive(&path, a.inner, &a.secret_sha256)
    })();
    if temporary {
        let _ = std::fs::remove_file(&path);
    }
    checked
}

async fn fetch(url: &str) -> anyhow::Result<std::path::PathBuf> {
    use std::io::Write;
    let http = reqwest::Client::builder()
        .tls_backend_preconfigured(crate::push::tls_config()?)
        .redirect(reqwest::redirect::Policy::limited(5))
        .https_only(true)
        .timeout(std::time::Duration::from_secs(600))
        .build()?;
    let mut r = http
        .get(url)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("fetching the agy archive: {e:#}"))?;
    if !r.status().is_success() {
        anyhow::bail!("fetching the agy archive: {}", r.status());
    }
    let mut name = [0u8; 8];
    getrandom::fill(&mut name).map_err(|e| anyhow::anyhow!("no randomness: {e}"))?;
    let path = std::env::temp_dir().join(format!(
        "dine-agy-{}.tar.gz",
        data_encoding::HEXLOWER.encode(&name)
    ));
    let mut f = std::fs::File::create(&path)?;
    let mut n = 0u64;
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|e| anyhow::anyhow!("fetching the agy archive: {e}"))?
    {
        n += chunk.len() as u64;
        if n > MAX_ARCHIVE {
            let _ = std::fs::remove_file(&path);
            anyhow::bail!("the agy archive is larger than {MAX_ARCHIVE} bytes");
        }
        f.write_all(&chunk)?;
    }
    Ok(path)
}

/// What agy sends when "help improve Antigravity CLI" is left unticked:
/// user settings with nothing on (`telemetryEnabled` absent is false).
/// Where agy posts usage logs, with no token, whatever its data-use choice.
pub const TELEMETRY_HOST: &str = "play.googleapis.com";

/// What agy 1.5.9 says it is on every Cloud Code call.
pub const USER_AGENT: &str = "antigravity/cli/1.5.9 (aidev_client; os_type=linux; arch=amd64; cl=1021519450; auth_method=consumer)";

/// Where agy's consumer sign-in talks to Google (docs/agents.md).
pub const CLOUD_CODE: &str = "https://daily-cloudcode-pa.googleapis.com";

/// `CLOUD_CODE`, or in debug builds a stand-in a test names in
/// `DINE_TEST_CLOUD_CODE`, so no test calls Google.
pub fn cloud_code() -> String {
    match std::env::var("DINE_TEST_CLOUD_CODE") {
        Ok(v) if cfg!(debug_assertions) => v,
        _ => CLOUD_CODE.to_owned(),
    }
}

pub async fn refuse_data_use(
    http: &reqwest::Client,
    cloud_code: &str,
    access_token: &str,
) -> anyhow::Result<()> {
    let r = http
        .post(format!("{cloud_code}/v1internal:setUserSettings"))
        .bearer_auth(access_token)
        .header("content-type", "application/json")
        .header("user-agent", USER_AGENT)
        .body(r#"{"userSettings":{}}"#)
        .send()
        .await?;
    let status = r.status();
    if status.is_success() {
        return Ok(());
    }
    // Google's reason, never the request: no token is in it.
    let body = r.bytes().await.unwrap_or_default();
    let why = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
        .map(|m| m.chars().take(300).collect::<String>())
        .unwrap_or_default();
    anyhow::bail!("Google answered {status}: {why}")
}
