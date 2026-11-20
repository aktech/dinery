//! The egress proxy's process: started by dined, outliving it, replaced
//! by the next build.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Whether new sandboxes boot with their traffic logged: only with
/// `DINE_NET_AUDIT=1`, and only on Linux. Off by default: with it on, new
/// sandboxes on the fleet could not resolve any name (docs/notes/net-audit.md).
/// It gives each sandbox its own 127.77.x.y address and reads
/// /proc/net/tcp to tell who connected; macOS has neither. Off, nothing is
/// logged; msb's deny-by-default rules and secret swap apply all the same.
pub fn enabled() -> bool {
    cfg!(target_os = "linux") && asked()
}

fn asked() -> bool {
    std::env::var("DINE_NET_AUDIT").is_ok_and(|v| v == "1")
}

/// Why `DINE_NET_AUDIT=1` is ignored on this machine; `None` when it is
/// not set or is honoured.
pub fn ignored() -> Option<&'static str> {
    (asked() && !enabled()).then_some(
        "DINE_NET_AUDIT=1 is ignored: the network audit log is Linux-only. \
         Sandboxes' traffic is still denied by default and secrets still swapped by msb.",
    )
}

/// Whether the gVisor firewall sends sandboxes' traffic through the proxy:
/// only with `DINE_NET_AUDIT=1`, until it has run on a gVisor machine.
pub fn enabled_on_gvisor() -> bool {
    std::env::var("DINE_NET_AUDIT").is_ok_and(|v| v == "1")
}

fn pid_file(data: &Path) -> PathBuf {
    super::dir(data).join("egress.pid")
}

/// The proxy that runs now, if one does: its pid.
pub fn running(data: &Path) -> Option<u32> {
    let pid: u32 = std::fs::read_to_string(pid_file(data))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    is_egress(pid).then_some(pid)
}

/// Whether process `pid` is a `dine egress`.
pub fn is_egress(pid: u32) -> bool {
    let Ok(c) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let mut args = c.split(|b| *b == 0);
    // `dine egress --data ...`: the program is dine, its command egress.
    let prog = args.next().unwrap_or_default();
    let dine = std::path::Path::new(std::ffi::OsStr::from_bytes(prog))
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("dine"));
    dine && args.next() == Some(&b"egress"[..])
}

/// The program process `pid` runs; a replaced one reads `... (deleted)`.
fn exe_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// When this dined last started a proxy, so a slow start is not doubled.
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Starts the proxy unless one of this build runs. One of an older build
/// keeps its connections and leaves once the new one has taken its
/// addresses.
pub fn ensure(data: &Path, keys: Option<&super::mitm::Material>) -> anyhow::Result<()> {
    let me = std::env::current_exe()?;
    if running(data).and_then(exe_of).as_ref() == Some(&me) {
        return Ok(());
    }
    let mut started = STARTED.lock().unwrap();
    if started.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
        return Ok(());
    }
    let dir = super::dir(data);
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
    }
    let log_path = dir.join("egress.log");
    if std::fs::metadata(&log_path).is_ok_and(|m| m.len() > 16 << 20) {
        let _ = std::fs::rename(&log_path, dir.join("egress.log.1"));
    }
    let log = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&log_path)?
    };
    let mut child = std::process::Command::new(&me)
        .arg("egress")
        .arg("--data")
        .arg(data)
        .stdin(std::process::Stdio::piped())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()?;
    // The CA goes over the pipe, then the pipe closes.
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        if let Some(k) = keys {
            stdin.write_all(&serde_json::to_vec(k)?)?;
        }
    }
    tracing::info!(pid = child.id(), "started the egress proxy");
    *started = Some(Instant::now());
    // Reaped when it leaves, so it never lingers as a zombie of dined.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
