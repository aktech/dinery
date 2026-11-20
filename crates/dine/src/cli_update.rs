//! `dine update`: this machine's self-update (docs/deploy.md).

use dine::client::Client;
use dine::paths::Paths;
use dine_proto::update::{Channel, UpdateEvent, UpdateStatus};
use dine_proto::{Request, Response};
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct UpdateArgs {
    /// Show what this machine runs, what is available, and how the last
    /// updates went (the default).
    #[arg(long)]
    status: bool,
    /// Check now, and install a newer build if this machine may (even
    /// when paused).
    #[arg(long, conflicts_with_all = ["pause", "resume"])]
    now: bool,
    /// Keep checking, but install nothing until --resume.
    #[arg(long, conflicts_with = "resume")]
    pause: bool,
    #[arg(long)]
    resume: bool,
    /// Turn self-update on.
    #[arg(long, conflicts_with = "disable")]
    enable: bool,
    /// Turn self-update off.
    #[arg(long)]
    disable: bool,
    /// edge: every commit on main that passed CI. stable: tagged releases.
    #[arg(long, value_parser = ["edge", "stable"])]
    channel: Option<String>,
    /// How often to check, like 10m, 1h or 600 (seconds).
    #[arg(long, value_name = "INTERVAL")]
    every: Option<String>,
    /// Install at most one build per this long, like 10m (at least 1m).
    #[arg(long, value_name = "INTERVAL")]
    gap: Option<String>,
    /// The longest an update waits for terminal typing to pause, like 30m
    /// (at least 1m).
    #[arg(long, value_name = "INTERVAL")]
    max_wait: Option<String>,
    /// The stored credential (`dine cred add`) holding a GitHub token that
    /// can read the repository's releases; `none` for a public repository.
    #[arg(long, value_name = "NAME")]
    cred: Option<String>,
    /// The GitHub repository whose releases hold the builds (owner/name).
    #[arg(long)]
    repo: Option<String>,
}

fn seconds(s: &str) -> anyhow::Result<u64> {
    let s = s.trim();
    let (n, unit) = match s.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((i, _)) => (&s[..i], &s[i..]),
        None => (s, "s"),
    };
    let n: u64 = n
        .parse()
        .map_err(|_| anyhow::anyhow!("{s:?} is not an interval like 10m"))?;
    Ok(match unit {
        "s" => n,
        "m" => n * 60,
        "h" => n * 3600,
        _ => anyhow::bail!("{s:?} is not an interval like 10m"),
    })
}

async fn status(c: Client, req: &Request) -> anyhow::Result<UpdateStatus> {
    match c.request(req).await? {
        Response::Update { status } => Ok(*status),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply {other:?}"),
    }
}

pub async fn run(c: Client, a: UpdateArgs, paths: &Paths) -> anyhow::Result<ExitCode> {
    let changes = a.enable
        || a.disable
        || a.channel.is_some()
        || a.every.is_some()
        || a.gap.is_some()
        || a.max_wait.is_some()
        || a.cred.is_some()
        || a.repo.is_some();
    let s = if changes {
        let mut settings = status(c, &Request::UpdateStatus).await?.settings;
        if a.enable || a.disable {
            settings.enabled = a.enable;
        }
        if let Some(ch) = a.channel {
            settings.channel = if ch == "stable" {
                Channel::Stable
            } else {
                Channel::Edge
            };
        }
        if let Some(e) = a.every {
            settings.interval_secs = seconds(&e)?;
        }
        if let Some(g) = a.gap {
            settings.min_gap_secs = seconds(&g)?;
        }
        if let Some(w) = a.max_wait {
            settings.max_wait_secs = seconds(&w)?;
        }
        if let Some(n) = a.cred {
            settings.cred = (n != "none").then_some(n);
        }
        if let Some(r) = a.repo {
            settings.repo = r;
        }
        status(
            Client::connect(&paths.socket).await?,
            &Request::UpdateSet { settings },
        )
        .await?
    } else if a.pause || a.resume {
        status(c, &Request::UpdatePause { paused: a.pause }).await?
    } else if a.now {
        println!("Checking...");
        status(c, &Request::UpdateNow).await?
    } else {
        status(c, &Request::UpdateStatus).await?
    };
    print(&s, dine::daemon::now());
    Ok(ExitCode::SUCCESS)
}

fn ago(now: u64, at: u64) -> String {
    let d = now.saturating_sub(at);
    match d {
        0..60 => format!("{d} s ago"),
        60..3600 => format!("{} min ago", d / 60),
        3600..86400 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86400),
    }
}

fn event(now: u64, e: &UpdateEvent) -> String {
    let what = if e.ok { "installed" } else { "failed" };
    format!(
        "{} {what} {}: {}",
        ago(now, e.at),
        e.build.short(),
        e.detail
    )
}

/// A whole number of hours, minutes or seconds, like "10 min".
fn span(n: u64) -> String {
    match n {
        n if n % 3600 == 0 => format!("{} h", n / 3600),
        n if n % 60 == 0 => format!("{} min", n / 60),
        n => format!("{n} s"),
    }
}

fn print(s: &UpdateStatus, now: u64) {
    let st = &s.settings;
    let on = if st.enabled {
        "on"
    } else {
        "off (`dine update --enable`)"
    };
    let paused = if st.paused { ", paused" } else { "" };
    println!(
        "Self-update: {on}, {} channel of {}, every {}, at most one install per {}, \
         waits up to {} for typing to pause{paused}",
        st.channel.as_str(),
        st.repo,
        span(st.interval_secs),
        span(st.min_gap_secs),
        span(st.max_wait_secs)
    );
    let r = &s.running;
    let commit = if r.commit.is_empty() {
        "a local build"
    } else {
        r.short()
    };
    println!(
        "Running: {commit} (serial {}, version {}) from {}",
        r.serial, r.version, s.exe
    );
    if let Some(b) = &s.blocked {
        println!("Cannot update itself: {b}");
    }
    match (s.checked_at, &s.error) {
        (None, _) => println!("Last check: none yet"),
        (Some(at), Some(e)) => println!("Last check: {}: {e}", ago(now, at)),
        (Some(at), None) => println!("Last check: {}", ago(now, at)),
    }
    if let Some(b) = &s.available {
        println!("Available: {} (serial {})", b.short(), b.serial);
    }
    if let Some(w) = &s.waiting {
        println!("Now: {w}");
    }
    if let Some(c) = &s.claim {
        println!(
            "Updating to {} since {}: journalctl --user -u {} -f",
            c.build.short(),
            ago(now, c.since),
            dine::update::helper_unit(&c.build)
        );
    }
    if !s.history.is_empty() {
        println!("History:");
        s.history
            .iter()
            .for_each(|e| println!("  {}", event(now, e)));
    }
    if !s.fleet.is_empty() {
        println!("Other machines:");
        for m in &s.fleet {
            let doing = match (&m.claim, &m.last) {
                (Some(c), _) if c.until > now => format!("updating to {}", c.build.short()),
                (_, Some(e)) => format!("last {}", event(now, e)),
                _ => "no updates yet".into(),
            };
            let name = if m.name.is_empty() {
                &m.machine
            } else {
                &m.name
            };
            let running = if m.running.commit.is_empty() {
                "a local build"
            } else {
                m.running.short()
            };
            println!("  {name}: runs {running}; {doing}");
        }
    }
}
