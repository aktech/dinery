//! `dine vitals SANDBOX` and `dine ls --range`: a sandbox's CPU and memory
//! over time, from dined's history of it (docs/usage.md#vitals).

use dine::client::Client;
use dine_proto::{Request, Response, Vitals, VitalsEvent, WorkspaceId, WorkspaceInfo};
use std::collections::HashMap;

fn now_ms() -> u64 {
    jiff::Timestamp::now().as_millisecond().max(0) as u64
}

/// Sandbox `workspace` from `range` (none: the last 15 minutes, every
/// reading), in at most `max_points`.
pub fn request(
    workspace: &WorkspaceId,
    range: Option<&str>,
    max_points: Option<u32>,
) -> anyhow::Result<Request> {
    let from_ms = range
        .map(|r| dine::vitals::range_from(r, now_ms()))
        .transpose()
        .map_err(anyhow::Error::msg)?;
    Ok(Request::Vitals {
        workspace: workspace.clone(),
        from_ms,
        to_ms: None,
        max_points: from_ms.and(max_points),
    })
}

async fn ask(c: Client, req: &Request) -> anyhow::Result<(u64, Vec<Vitals>, Vec<VitalsEvent>)> {
    match c.request(req).await? {
        Response::Vitals {
            step_ms,
            samples,
            events,
            ..
        } => Ok((step_ms, samples, events)),
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected reply: {other:?}"),
    }
}

/// Each sandbox's PEAK and AVG CPU over `range`, for `dine ls --range`.
pub async fn ranged<F: std::future::Future<Output = anyhow::Result<Client>>>(
    connect: impl Fn() -> F,
    workspaces: &[WorkspaceInfo],
    range: &str,
) -> anyhow::Result<HashMap<WorkspaceId, (String, String)>> {
    let mut out = HashMap::new();
    for w in workspaces {
        let (_, samples, _) = ask(connect().await?, &request(&w.id, Some(range), Some(1))?).await?;
        out.insert(w.id.clone(), dine::vitals::summary_cells(&samples));
    }
    Ok(out)
}

/// When `ms` was, as a UTC date and time.
fn when(ms: u64) -> String {
    jiff::Timestamp::from_millisecond(ms as i64)
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| "-".into())
}

fn mib(m: Option<u32>) -> String {
    m.map_or("-".into(), dine::resize::size)
}

fn cores(m: Option<u32>) -> String {
    m.map_or("-".into(), |m| {
        format!("{}.{:02}", m / 1000, (m % 1000 + 5) / 10)
    })
}

/// `dine vitals SANDBOX [--range R]`: one line per reading or span, then
/// what happened to the sandbox then.
pub async fn show(c: Client, workspace: &WorkspaceId, range: Option<&str>) -> anyhow::Result<()> {
    let (step_ms, samples, events) = ask(c, &request(workspace, range, Some(200))?).await?;
    match step_ms {
        0 => println!("every reading:"),
        s => println!("each line sums up {} s (average, then peak):", s / 1000),
    }
    println!(
        "{:<20} {:<10} {:<10} {:<10} {:<7} PEAK CPU",
        "TIME (UTC)", "MEM", "PEAK", "LIMIT", "CPU"
    );
    for v in &samples {
        println!(
            "{:<20} {:<10} {:<10} {:<10} {:<7} {}",
            when(v.at_ms),
            mib(v.memory_mib),
            mib(v.memory_max_mib),
            mib(v.memory_limit_mib),
            cores(v.cpu_milli),
            cores(v.cpu_max_milli),
        );
    }
    if samples.is_empty() {
        println!("(no readings in this range)");
    }
    for e in &events {
        let what = match (&e.process, e.memory_limit_mib) {
            (Some(p), _) => format!(" killed {p}"),
            (None, Some(l)) => format!(" limit {}", dine::resize::size(l)),
            (None, None) => String::new(),
        };
        println!("{}  {:?}{what}", when(e.at_ms), e.kind);
    }
    Ok(())
}
