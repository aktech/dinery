//! Where sandboxes live on the host: each in its own systemd unit, a
//! transient scope under `dine-sandboxes.slice`, never in dined's.
//!
//! microsandbox boots a VM by forking `msb machine` from whichever `msb`
//! command started it, and gVisor forks its sandbox from `runsc run`. A
//! forked process stays in its parent's cgroup, so a VM started straight
//! from dined lives in dined.service: when systemd stops that unit (a
//! crash with `OOMPolicy=stop`, an OOM kill, a restart) every VM in it
//! dies. So every backend command that can boot a VM runs inside a new
//! scope of its sandbox's own (`systemd-run --scope`): the VM it forks is
//! born there, with a memory limit from the sandbox's size, and an OOM in
//! one sandbox kills only that sandbox. dined restarting, crashing or being
//! OOM-killed leaves every scope, VM and agent untouched.
//!
//! VMs started before this existed sit in dined.service; `adopt` moves
//! them into scopes of their own without restarting them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::process::Command;

/// The slice every sandbox's scope goes in.
pub const SLICE: &str = "dine-sandboxes.slice";

/// Host memory a VM needs besides its guest's: the VMM, the network stack
/// and TLS proxy that run in `msb machine`, and buffers. Page cache of the
/// sandbox's disk is charged to the scope too, but the kernel reclaims it
/// before it kills anything.
pub const VM_OVERHEAD_MIB: u32 = 512;

/// How a sandbox of `memory_mib` is limited, and what it costs the host:
/// past `max` the kernel OOM-kills it; past `high` it is throttled and its
/// cache reclaimed first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub high_mib: u32,
    pub max_mib: u32,
}

impl Limits {
    pub fn for_memory(memory_mib: u32) -> Limits {
        let max_mib = memory_mib.saturating_add(VM_OVERHEAD_MIB);
        Limits {
            high_mib: max_mib - VM_OVERHEAD_MIB / 4,
            max_mib,
        }
    }

    fn properties(&self) -> [String; 2] {
        [
            format!("MemoryMax={}M", self.max_mib),
            format!("MemoryHigh={}M", self.high_mib),
        ]
    }
}

/// The program `var` names, or `default`: how tests stand in for systemd's tools.
pub fn program(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| default.into())
}

/// How dined places the sandboxes it boots.
#[derive(Debug, Clone)]
pub enum Units {
    /// In a scope of their own, through systemd's `systemd-run`.
    Systemd {
        run: PathBuf,
        systemctl: PathBuf,
        /// For `adopt`, which `systemd-run` cannot do.
        busctl: PathBuf,
        /// For a failed boot's unit journal.
        journalctl: PathBuf,
        /// `--user`: dined runs under a user manager, not as root.
        user: bool,
    },
    /// Where dined runs. Only where there is no systemd (a container, a
    /// test host): there a VM shares dined's fate, and dined says so at start.
    Inline,
}

impl Units {
    /// Scopes through this `systemd-run`, under the user's manager unless
    /// dined runs as root.
    pub fn systemd(
        run: impl Into<PathBuf>,
        systemctl: impl Into<PathBuf>,
        busctl: impl Into<PathBuf>,
        journalctl: impl Into<PathBuf>,
    ) -> Units {
        Units::Systemd {
            run: run.into(),
            systemctl: systemctl.into(),
            busctl: busctl.into(),
            journalctl: journalctl.into(),
            user: !rustix::process::getuid().is_root(),
        }
    }

    /// `DINE_SANDBOX_UNITS=systemd|inline` chooses; otherwise systemd when a
    /// test scope can be made, which is the case under any systemd that
    /// runs dined. `DINE_SYSTEMD_RUN`, `DINE_SYSTEMCTL`, `DINE_BUSCTL` and
    /// `DINE_JOURNALCTL` name the programs.
    pub fn from_env() -> Units {
        let units = Units::systemd(
            program("DINE_SYSTEMD_RUN", "systemd-run"),
            program("DINE_SYSTEMCTL", "systemctl"),
            program("DINE_BUSCTL", "busctl"),
            program("DINE_JOURNALCTL", "journalctl"),
        );
        let setting = std::env::var("DINE_SANDBOX_UNITS").ok();
        Units::for_host(crate::sandbox::Host::here(), setting.as_deref(), units)
    }

    /// How sandboxes are placed on `host`, with `setting` (the text of
    /// `DINE_SANDBOX_UNITS`, if set) and `units` to use when systemd can.
    /// macOS has no systemd: sandboxes are dined's children there, kept
    /// running across a dined restart by launchd (`AbandonProcessGroup`).
    pub fn for_host(host: crate::sandbox::Host, setting: Option<&str>, units: Units) -> Units {
        if host == crate::sandbox::Host::MacOs {
            if setting == Some("systemd") {
                tracing::warn!("DINE_SANDBOX_UNITS=systemd: macOS has no systemd");
            }
            tracing::info!(
                "sandboxes run as dined's children under launchd (macOS has no systemd units)"
            );
            return Units::Inline;
        }
        match setting {
            Some("systemd") => units,
            Some("inline") => Units::Inline,
            other => {
                if let Some(v) = other {
                    tracing::error!("DINE_SANDBOX_UNITS={v}: use systemd or inline");
                }
                match units.probe() {
                    Ok(()) => units,
                    Err(e) => {
                        tracing::error!(
                            "sandboxes cannot get systemd units of their own ({e}); they run inside dined's and stop if dined's unit stops"
                        );
                        Units::Inline
                    }
                }
            }
        }
    }

    /// Makes and ends one empty scope, to see that scopes can be made.
    fn probe(&self) -> Result<(), String> {
        let Units::Systemd { run, user, .. } = self else {
            return Ok(());
        };
        let mut c = std::process::Command::new(run);
        if *user {
            c.arg("--user");
        }
        let out = c
            .args(["--scope", "--quiet", "--collect"])
            .arg(format!("--slice={SLICE}"))
            .arg(format!("--unit={}", scope_name("dine-probe")))
            .args(["--", "true"])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("{}: {e}", run.display()))?;
        match out.status.success() {
            true => Ok(()),
            false => Err(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
        }
    }

    /// A command that runs `program` so that every process it leaves
    /// behind (the VM it boots) belongs to a new scope of `sandbox`'s,
    /// limited for `memory_mib` of guest memory, and that scope's name.
    pub fn command(
        &self,
        sandbox: &str,
        memory_mib: u32,
        program: &Path,
    ) -> (Command, Option<String>) {
        match self {
            Units::Inline => (Command::new(program), None),
            Units::Systemd { run, user, .. } => {
                let unit = scope_name(sandbox);
                let mut c = Command::new(run);
                if *user {
                    c.arg("--user");
                }
                c.args(["--scope", "--quiet", "--collect"])
                    .arg(format!("--slice={SLICE}"))
                    .arg(format!("--unit={unit}"))
                    .arg(format!("--description=dine sandbox {sandbox}"));
                for p in Limits::for_memory(memory_mib).properties() {
                    c.args(["-p", &p]);
                }
                c.arg("--").arg(program);
                (c, Some(unit))
            }
        }
    }

    /// What the journal holds about `unit` (its start, its end, an OOM
    /// kill), or why it could not be read. A unit's lines outlive the
    /// unit, which `--collect` removes once its processes are gone.
    pub async fn journal(&self, unit: &str) -> String {
        let Units::Systemd {
            journalctl, user, ..
        } = self
        else {
            return "(no systemd units on this machine)".into();
        };
        let mut c = Command::new(journalctl);
        if *user {
            c.arg("--user");
        }
        c.args(["-u", unit, "--no-pager", "-o", "short-iso", "-n", "200"])
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        match tokio::time::timeout(std::time::Duration::from_secs(10), c.output()).await {
            Ok(Ok(out)) => {
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                let err = String::from_utf8_lossy(&out.stderr);
                if !err.trim().is_empty() {
                    text.push_str(&format!("\n(journalctl: {})", err.trim()));
                }
                text
            }
            Ok(Err(e)) => format!("(journalctl did not run: {e})"),
            Err(_) => "(journalctl took more than 10 s)".into(),
        }
    }
}

impl Units {
    /// Moves sandbox `sandbox`'s running VM into a new scope of its own
    /// (for `memory_mib` of guest memory) when it is not in one: a VM booted
    /// by a dined from before units, or while systemd was unreachable. The
    /// VM keeps running; nothing in it notices. True when one was moved.
    pub async fn adopt(&self, sandbox: &str, memory_mib: u32) -> anyhow::Result<bool> {
        let Units::Systemd { busctl, user, .. } = self else {
            return Ok(false);
        };
        let procs = Procs::read();
        let pids: Vec<u32> = procs
            .vm(sandbox)
            .into_iter()
            .filter(|pid| !in_sandbox_slice(*pid))
            .flat_map(|pid| procs.tree(pid))
            .collect();
        if pids.is_empty() {
            return Ok(false);
        }
        let limits = Limits::for_memory(memory_mib);
        let bytes = |mib: u32| (u64::from(mib) << 20).to_string();
        let mut c = Command::new(busctl);
        if *user {
            c.arg("--user");
        }
        c.args([
            "call",
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "StartTransientUnit",
            "ssa(sv)a(sa(sv))",
        ])
        .arg(scope_name(sandbox))
        .args(["fail", "6"])
        .args(["Description", "s"])
        .arg(format!("dine sandbox {sandbox}"))
        .args(["Slice", "s", SLICE])
        .args(["CollectMode", "s", "inactive-or-failed"])
        .args(["MemoryMax", "t", &bytes(limits.max_mib)])
        .args(["MemoryHigh", "t", &bytes(limits.high_mib)])
        .args(["PIDs", "au", &pids.len().to_string()])
        .args(pids.iter().map(u32::to_string))
        .arg("0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
        let out = c.output().await?;
        anyhow::ensure!(
            out.status.success(),
            "moving {sandbox} into a unit of its own: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        Ok(true)
    }
}

impl Units {
    /// Sets the memory limits of sandbox `sandbox`'s running unit for
    /// `memory_mib` of guest memory, for a size that changes live.
    pub async fn set_memory(&self, sandbox: &str, memory_mib: u32) -> anyhow::Result<()> {
        let Units::Systemd {
            systemctl, user, ..
        } = self
        else {
            return Ok(());
        };
        let ctl = || {
            let mut c = Command::new(systemctl);
            if *user {
                c.arg("--user");
            }
            c.stdin(std::process::Stdio::null()).kill_on_drop(true);
            c
        };
        let out = ctl()
            .args([
                "list-units",
                "--type=scope",
                "--state=active",
                "--plain",
                "--no-legend",
                "--no-pager",
            ])
            .arg(format!("{sandbox}-*.scope"))
            .output()
            .await?;
        anyhow::ensure!(out.status.success(), "listing the units of {sandbox}");
        let listed = String::from_utf8_lossy(&out.stdout).into_owned();
        for unit in listed.lines().filter_map(|l| l.split_whitespace().next()) {
            let out = ctl()
                .args(["set-property", "--runtime", unit])
                .args(Limits::for_memory(memory_mib).properties())
                .output()
                .await?;
            anyhow::ensure!(
                out.status.success(),
                "setting the memory of {unit}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(())
    }
}

/// Memory the kernel never reclaims from dined and the relay to make room
/// for sandboxes (`MemoryMin`), so a sandbox that grows is throttled and
/// killed while they keep running. Within the reserve admission keeps.
pub const PROTECTED: [(&str, &str); 2] = [("dined.service", "1G"), ("dine-relay.service", "256M")];

impl Units {
    /// Under systemd, protects dined's unit and the relay's, when it runs,
    /// from reclaim (`MemoryMin`) and from systemd-oomd (`avoid`: taken
    /// only when nothing else can be), at runtime, so a unit file written
    /// by an older dine or a playbook gets it too.
    pub async fn protect_host_services(&self) {
        let Units::Systemd {
            systemctl, user, ..
        } = self
        else {
            return;
        };
        if std::env::var_os("INVOCATION_ID").is_none() {
            return;
        }
        let ctl = || {
            let mut c = Command::new(systemctl);
            if *user {
                c.arg("--user");
            }
            c.stdin(std::process::Stdio::null()).kill_on_drop(true);
            c
        };
        for (unit, min) in PROTECTED {
            let active = ctl()
                .args(["is-active", "--quiet", unit])
                .status()
                .await
                .is_ok_and(|s| s.success());
            if !active {
                continue;
            }
            let out = ctl()
                .args(["set-property", "--runtime", unit])
                .arg(format!("MemoryMin={min}"))
                .arg("ManagedOOMPreference=avoid")
                .output()
                .await;
            match out {
                Ok(o) if o.status.success() => {}
                Ok(o) => tracing::warn!(
                    "protecting {unit}'s memory: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                ),
                Err(e) => tracing::warn!("protecting {unit}'s memory: {e}"),
            }
        }
    }
}

/// Whether `pid` is already in a sandbox's scope.
fn in_sandbox_slice(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/cgroup"))
        .is_ok_and(|c| c.contains(&format!("/{SLICE}/")))
}

/// This user's processes, by pid: their arguments and parent.
struct Procs(Vec<(u32, u32, Vec<String>)>);

impl Procs {
    fn read() -> Procs {
        let mut out = Vec::new();
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(cmd) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
                continue;
            };
            let args = cmd
                .split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect();
            let ppid = std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .ok()
                .and_then(|s| {
                    s.rsplit(')')
                        .next()?
                        .split_whitespace()
                        .nth(1)?
                        .parse()
                        .ok()
                })
                .unwrap_or(0);
            out.push((pid, ppid, args));
        }
        Procs(out)
    }

    /// The `msb machine` processes running sandbox `name`'s VM.
    fn vm(&self, name: &str) -> Vec<u32> {
        self.0
            .iter()
            .filter(|(_, _, a)| {
                a.iter().any(|x| x == "machine")
                    && a.windows(2).any(|w| w[0] == "--name" && w[1] == name)
            })
            .map(|(pid, _, _)| *pid)
            .collect()
    }

    /// `pid` and every process below it.
    fn tree(&self, pid: u32) -> Vec<u32> {
        let mut out = vec![pid];
        let mut i = 0;
        while i < out.len() {
            let parent = out[i];
            out.extend(self.0.iter().filter(|p| p.1 == parent).map(|p| p.0));
            i += 1;
        }
        out
    }
}

/// A new scope's name. Each boot gets its own: while `msb modify --restart`
/// boots the new VM, the old one may still hold the previous scope.
/// `<sandbox>-<ms>-<n>.scope`: `ms` is when it was made, which
/// `memory::working_set` reads as when the sandbox's VM booted.
fn scope_name(sandbox: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!("{sandbox}-{ms}-{n}.scope")
}
