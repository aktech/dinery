//! Fetches a container image pinned by digest from Docker Hub, for the gVisor
//! backend, which has no image store of its own. Every manifest and layer is
//! checked against the digest that names it before it is used.
//!
//! Each layer is unpacked into its own empty directory and the layers are
//! stacked with overlayfs, the way container engines do it. Nothing is ever
//! unpacked on top of an earlier layer, so a symlink in one layer cannot
//! steer a later layer's files outside the image.

use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const REGISTRY: &str = "https://registry-1.docker.io";
const ACCEPT: &str = "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.v2+json";
/// Largest manifest or index dined reads.
const MAX_MANIFEST: usize = 4 * 1024 * 1024;

/// A Docker Hub image pinned by its sha256 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRef {
    pub repo: String,
    pub digest: String,
}

impl FromStr for ImageRef {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<ImageRef> {
        let Some((name, digest)) = s.split_once('@') else {
            anyhow::bail!("{s} is not pinned by digest");
        };
        let hex = digest.strip_prefix("sha256:").unwrap_or("");
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            anyhow::bail!("{digest} is not a sha256 digest");
        }
        let name = name.split_once(':').map_or(name, |(n, _tag)| n);
        let first = name.split('/').next().unwrap_or("");
        if first.contains(['.', ':']) || first == "localhost" {
            anyhow::bail!("{s}: only Docker Hub images are supported");
        }
        let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-/".contains(c);
        if name.is_empty() || !name.chars().all(ok) {
            anyhow::bail!("{name:?} is not an image name");
        }
        let repo = match name.contains('/') {
            true => name.to_owned(),
            false => format!("library/{name}"),
        };
        Ok(ImageRef {
            repo,
            digest: digest.to_owned(),
        })
    }
}

pub fn verify(bytes: &[u8], digest: &str) -> anyhow::Result<()> {
    let got = format!(
        "sha256:{}",
        data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
    );
    anyhow::ensure!(got == digest, "content is {got}, expected {digest}");
    Ok(())
}

#[derive(serde::Deserialize)]
struct Descriptor {
    digest: String,
    platform: Option<Platform>,
}

#[derive(serde::Deserialize)]
struct Platform {
    architecture: String,
    os: String,
}

#[derive(serde::Deserialize)]
struct Document {
    manifests: Option<Vec<Descriptor>>,
    layers: Option<Vec<Descriptor>>,
}

/// For an image index, the digest of its linux/amd64 manifest. `None` when
/// the document is already a single manifest.
pub fn platform_manifest(doc: &[u8]) -> anyhow::Result<Option<String>> {
    let d: Document = serde_json::from_slice(doc)?;
    let Some(manifests) = d.manifests else {
        return Ok(None);
    };
    manifests
        .into_iter()
        .find(|m| {
            m.platform
                .as_ref()
                .is_some_and(|p| p.os == "linux" && p.architecture == "amd64")
        })
        .map(|m| Some(m.digest))
        .ok_or_else(|| anyhow::anyhow!("the image has no linux/amd64 build"))
}

pub fn layer_digests(manifest: &[u8]) -> anyhow::Result<Vec<String>> {
    let d: Document = serde_json::from_slice(manifest)?;
    let layers = d
        .layers
        .ok_or_else(|| anyhow::anyhow!("the manifest lists no layers"))?;
    Ok(layers.into_iter().map(|l| l.digest).collect())
}

/// A deletion recorded by a layer, as a path inside that layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whiteout {
    /// `.wh.<name>`: the file or directory of that name in lower layers is gone.
    File(PathBuf),
    /// `.wh..wh..opq`: everything lower layers had in this directory is gone.
    Opaque(PathBuf),
}

/// The whiteouts in a layer's file list (`tar -t` output). Any path that
/// could climb out of the layer is refused.
pub fn whiteouts(listing: &str) -> anyhow::Result<Vec<Whiteout>> {
    let mut out = Vec::new();
    for line in listing.lines() {
        let path = Path::new(line);
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(hidden) = name.strip_prefix(".wh.") else {
            continue;
        };
        let mut dir = PathBuf::new();
        for c in path.parent().unwrap_or(Path::new("")).components() {
            match c {
                Component::Normal(c) => dir.push(c),
                Component::RootDir | Component::CurDir => {}
                _ => anyhow::bail!("refusing the layer path {line:?}"),
            }
        }
        if hidden == ".wh..opq" {
            out.push(Whiteout::Opaque(dir));
        } else if hidden.is_empty() || hidden == "." || hidden == ".." || hidden.contains('/') {
            anyhow::bail!("refusing the layer path {line:?}");
        } else {
            out.push(Whiteout::File(dir.join(hidden)));
        }
    }
    Ok(out)
}

/// Turns a layer's whiteouts into overlayfs ones: a 0/0 character device
/// for a removed file, the `trusted.overlay.opaque` mark for a cleared
/// directory. Needs root, like the overlay mounts that use them.
fn convert_whiteouts(layer: &Path, list: &[Whiteout]) -> anyhow::Result<()> {
    let root = std::fs::canonicalize(layer)?;
    // A whiteout's directory must be a real directory inside the layer.
    let inside = |dir: &Path| -> anyhow::Result<PathBuf> {
        let real = std::fs::canonicalize(root.join(dir))?;
        anyhow::ensure!(
            real.starts_with(&root),
            "{} leaves the layer",
            dir.display()
        );
        Ok(real)
    };
    for w in list {
        match w {
            Whiteout::File(p) => {
                let dir = inside(p.parent().unwrap_or(Path::new("")))?;
                let name = p.file_name().expect("checked in whiteouts");
                let marker = dir.join(format!(".wh.{}", name.to_string_lossy()));
                std::fs::remove_file(&marker)?;
                whiteout(&dir.join(name))?;
            }
            Whiteout::Opaque(d) => {
                let dir = inside(d)?;
                std::fs::remove_file(dir.join(".wh..wh..opq"))?;
                rustix::fs::lsetxattr(
                    &dir,
                    "trusted.overlay.opaque",
                    b"y",
                    rustix::fs::XattrFlags::empty(),
                )?;
            }
        }
    }
    Ok(())
}

fn client() -> anyhow::Result<reqwest::Client> {
    // Blobs redirect to Docker's CDN; reqwest drops the token on the way.
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(crate::push::tls_config()?)
        .https_only(true)
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()?)
}

/// Downloads every layer of `image` and unpacks each into `layers/<n>`, in
/// order from the bottom. Returns how many layers there are.
pub async fn pull(image: &str, layers: &Path, progress: impl Fn(&str)) -> anyhow::Result<usize> {
    let image: ImageRef = image.parse()?;
    let http = client()?;
    #[derive(serde::Deserialize)]
    struct Token {
        token: String,
    }
    let token: Token = serde_json::from_slice(
        &http
            .get(format!(
                "https://auth.docker.io/token?service=registry.docker.io&scope=repository:{}:pull",
                image.repo
            ))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?,
    )?;
    let manifest = |digest: String| {
        let req = http
            .get(format!("{REGISTRY}/v2/{}/manifests/{digest}", image.repo))
            .header("Accept", ACCEPT)
            .bearer_auth(&token.token);
        async move {
            let body = req.send().await?.error_for_status()?.bytes().await?;
            anyhow::ensure!(body.len() <= MAX_MANIFEST, "the manifest is too large");
            verify(&body, &digest)?;
            anyhow::Ok(body)
        }
    };
    let mut doc = manifest(image.digest.clone()).await?;
    if let Some(platform) = platform_manifest(&doc)? {
        doc = manifest(platform).await?;
    }
    let digests = layer_digests(&doc)?;
    std::fs::create_dir_all(layers)?;
    for (n, digest) in digests.iter().enumerate() {
        progress(&format!(
            "downloading the base image (layer {} of {})",
            n + 1,
            digests.len()
        ));
        let blob = layers.join(format!("{n}.tar.gz"));
        let mut resp = http
            .get(format!("{REGISTRY}/v2/{}/blobs/{digest}", image.repo))
            .bearer_auth(&token.token)
            .send()
            .await?
            .error_for_status()?;
        let mut file = tokio::fs::File::create(&blob).await?;
        let mut hash = Sha256::new();
        while let Some(chunk) = resp.chunk().await? {
            hash.update(&chunk);
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        let got = format!(
            "sha256:{}",
            data_encoding::HEXLOWER.encode(&hash.finalize())
        );
        anyhow::ensure!(&got == digest, "layer {digest} arrived as {got}");
        let dir = layers.join(n.to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let listing = tar(&["-tzf".as_ref(), blob.as_os_str()]).await?;
        let list = whiteouts(&listing)?;
        tar(&[
            "-xzf".as_ref(),
            blob.as_os_str(),
            "-C".as_ref(),
            dir.as_os_str(),
            "--numeric-owner".as_ref(),
            "--same-owner".as_ref(),
            "--preserve-permissions".as_ref(),
        ])
        .await?;
        convert_whiteouts(&dir, &list)?;
        std::fs::remove_file(&blob)?;
    }
    Ok(digests.len())
}

/// Runs the host's `tar`; image layers are plain gzipped tarballs.
async fn tar(args: &[&std::ffi::OsStr]) -> anyhow::Result<String> {
    let out = tokio::process::Command::new("tar")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .await?;
    anyhow::ensure!(
        out.status.success(),
        "tar failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// An overlayfs "deleted" marker: a 0:0 character device. Only gVisor
/// machines, which are Linux, unpack layers this way.
#[cfg(target_os = "linux")]
fn whiteout(path: &Path) -> std::io::Result<()> {
    rustix::fs::mknodat(
        rustix::fs::CWD,
        path,
        rustix::fs::FileType::CharacterDevice,
        rustix::fs::Mode::empty(),
        rustix::fs::makedev(0, 0),
    )?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn whiteout(path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(format!(
        "{}: overlayfs layers are unpacked on Linux only",
        path.display()
    )))
}
