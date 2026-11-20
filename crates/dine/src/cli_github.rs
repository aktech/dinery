//! `dine github usage`: where the GitHub tokens' hourly limits went.

use dine_proto::github_usage::{Bucket, Usage};

#[derive(clap::Subcommand)]
pub enum GithubCmd {
    /// GitHub calls in the last hour: dined's own by what asked and with
    /// which credential, each sandbox's from the network audit log, and
    /// each GitHub token's limits now (asking them costs nothing).
    Usage,
}

fn when(reset: u64) -> String {
    let now = jiff::Timestamp::now().as_second().max(0) as u64;
    format!("resets in {} min", reset.saturating_sub(now).div_ceil(60))
}

fn bucket(name: &str, b: &Option<Bucket>) -> String {
    match b {
        Some(b) => format!(
            "{name} {}/{} used, {} left, {}",
            b.used,
            b.limit,
            b.remaining,
            when(b.reset)
        ),
        None => format!("{name} unknown"),
    }
}

/// `u` as the lines `dine github usage` prints.
pub fn lines(u: &Usage) -> Vec<String> {
    let mut out = vec![format!("GitHub limits now (asked by {}):", u.machine)];
    if u.limits.is_empty() {
        out.push("  no GitHub credential is stored".into());
    }
    for l in &u.limits {
        out.push(match &l.error {
            Some(e) => format!("  {}: {e}", l.credential),
            None => format!(
                "  {}: {}; {}",
                l.credential,
                bucket("REST", &l.core),
                bucket("GraphQL", &l.graphql)
            ),
        });
    }
    out.push(format!(
        "dined's own calls in the last hour ({}):",
        u.machine
    ));
    if u.dine.is_empty() {
        out.push("  none".into());
    }
    for d in &u.dine {
        let mut s = format!(
            "  {:<12} {:<20} {:>5} calls",
            d.source, d.credential, d.calls
        );
        if d.not_modified > 0 {
            s += &format!(", {} unchanged (free)", d.not_modified);
        }
        if d.held > 0 {
            s += &format!(", {} held for the limit", d.held);
        }
        out.push(s);
    }
    out.push("Sandboxes' calls to api.github.com in the last hour (network audit log):".into());
    if u.sandboxes.is_empty() {
        out.push("  none recorded".into());
    }
    for s in &u.sandboxes {
        out.push(match s.requests {
            0 => format!("  {:<20} {:>5} connections", s.sandbox, s.connections),
            n => format!("  {:<20} {:>5} requests", s.sandbox, n),
        });
    }
    out
}

pub async fn run(c: dine::client::Client, cmd: GithubCmd) -> anyhow::Result<()> {
    match cmd {
        GithubCmd::Usage => match c.request(&dine_proto::Request::GithubUsage).await? {
            dine_proto::Response::GithubUsage { usage } => {
                for l in lines(&usage) {
                    println!("{l}");
                }
                Ok(())
            }
            dine_proto::Response::Error { message } => anyhow::bail!(message),
            other => anyhow::bail!("unexpected answer: {other:?}"),
        },
    }
}
