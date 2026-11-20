//! `dine audit net` and `dine audit verify`: the network audit log
//! (docs/notes/net-audit.md).

use clap::{Args, Subcommand};
use dine_proto::netaudit::{Event, NetQuery, Phase, Record, SummaryRow};
use dine_proto::{Request, Response};

#[derive(Subcommand, Debug, Clone)]
pub enum AuditCmd {
    /// Every outbound call of this machine's sandboxes, newest last: to
    /// where, how much, with which credential (never what it carried).
    /// A signed-in person sees their own sandboxes'.
    Net(NetArgs),
    /// Check the log's hash chains on this machine: a changed, removed or
    /// added line shows here.
    Verify,
}

#[derive(Args, Debug, Clone, Default)]
pub struct NetArgs {
    /// Only this sandbox (its workspace id).
    #[arg(long)]
    pub sandbox: Option<String>,
    /// Only the sandboxes of this person (an email, or `owner`).
    #[arg(long)]
    pub user: Option<String>,
    /// Only calls to this host or its subdomains.
    #[arg(long)]
    pub host: Option<String>,
    /// Only calls dine put this credential in (its name).
    #[arg(long = "cred")]
    pub credential: Option<String>,
    /// From this time: an age (`30m`, `2h`, `7d`) or an RFC 3339 time.
    #[arg(long)]
    pub since: Option<String>,
    /// Before this time, as --since.
    #[arg(long)]
    pub until: Option<String>,
    /// Only what dine refused.
    #[arg(long)]
    pub blocked: bool,
    /// Only these kinds: conn, http, dns, blocked, loss (repeatable).
    #[arg(long = "kind")]
    pub kinds: Vec<String>,
    /// The most records shown, the newest (default and most: 5000).
    #[arg(long, default_value_t = 0)]
    pub limit: usize,
    /// Counts per hour, sandbox and host instead of each call.
    #[arg(long)]
    pub summary: bool,
    /// Every machine of the fleet, not only this one.
    #[arg(long)]
    pub fleet: bool,
}

/// A time as `--since` takes it, in Unix milliseconds, `now_ms` being now.
pub fn parse_time(s: &str, now_ms: u64) -> anyhow::Result<u64> {
    let s = s.trim();
    let unit = |c: char| match c {
        's' => Some(1_000),
        'm' => Some(60_000),
        'h' => Some(3_600_000),
        'd' => Some(86_400_000),
        _ => None,
    };
    if let Some(last) = s.chars().last()
        && let Some(ms) = unit(last)
        && let Ok(n) = s[..s.len() - 1].parse::<u64>()
    {
        return Ok(now_ms.saturating_sub(n * ms));
    }
    let t: jiff::Timestamp = s.parse().map_err(|_| {
        anyhow::anyhow!("{s:?} is not an age like 2h or a time like 2026-11-29T10:00:00Z")
    })?;
    Ok(t.as_millisecond().max(0) as u64)
}

impl NetArgs {
    pub fn request(&self, now_ms: u64) -> anyhow::Result<Request> {
        let time = |t: &Option<String>| t.as_deref().map(|s| parse_time(s, now_ms)).transpose();
        Ok(Request::NetAudit {
            query: NetQuery {
                sandbox: self.sandbox.clone(),
                user: self.user.clone(),
                host: self.host.clone(),
                credential: self.credential.clone(),
                since_ms: time(&self.since)?,
                until_ms: time(&self.until)?,
                blocked_only: self.blocked,
                kinds: self.kinds.clone(),
                limit: self.limit,
            },
            summary: self.summary,
            fleet: self.fleet,
        })
    }
}

/// The answer as the terminal shows it.
pub fn render(r: Response, summary: bool) -> anyhow::Result<String> {
    let parts = match r {
        Response::NetAudit { parts } => parts,
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    };
    let fleet = parts.len() > 1;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut notes = Vec::new();
    for p in &parts {
        if let Some(e) = &p.error {
            notes.push(format!("{}: no answer: {e}", p.machine));
        }
        if p.more {
            notes.push(format!(
                "{}: older records left out; narrow with --since or --limit",
                p.machine
            ));
        }
        if p.lost > 0 {
            notes.push(format!(
                "{}: {} records could not be written in this time (counted, not shown)",
                p.machine, p.lost
            ));
        }
    }
    let mut head = if summary {
        vec![
            "HOUR",
            "SANDBOX",
            "OWNER",
            "HOST",
            "REQUESTS",
            "CONNS",
            "DNS",
            "BLOCKED",
            "UP",
            "DOWN",
            "CREDENTIALS",
        ]
    } else {
        vec![
            "TIME",
            "SANDBOX",
            "OWNER",
            "KIND",
            "HOST",
            "DESTINATION",
            "DETAIL",
        ]
    };
    if fleet {
        head.insert(0, "MACHINE");
    }
    for p in &parts {
        if summary {
            for s in &p.rows {
                let mut row = summary_row(s);
                if fleet {
                    row.insert(0, p.machine.clone());
                }
                rows.push(row);
            }
        } else {
            for r in p.records.iter().filter(|r| !r.is_meta()) {
                let mut row = record_row(r);
                if fleet {
                    row.insert(0, p.machine.clone());
                }
                rows.push(row);
            }
        }
    }
    let mut out = String::new();
    if rows.is_empty() {
        out.push_str("No records.\n");
    } else {
        out.push_str(&table(&head, &rows));
    }
    for n in notes {
        out.push_str(&n);
        out.push('\n');
    }
    Ok(out)
}

/// Columns padded to their widest cell; the last one is not padded.
fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let n = head.len();
    let mut w: Vec<usize> = head.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(n) {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let mut s = String::new();
        for (i, c) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                s.push_str(c);
            } else {
                s.push_str(c);
                s.push_str(&" ".repeat(w[i] - c.chars().count() + 2));
            }
        }
        s.trim_end().to_string() + "\n"
    };
    let mut out = line(head.to_vec());
    for r in rows {
        out.push_str(&line(r.iter().map(String::as_str).collect()));
    }
    out
}

fn time(ms: u64) -> String {
    jiff::Timestamp::from_millisecond(ms as i64)
        .map(|t| t.strftime("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

fn bytes(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1}G", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1}M", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{:.1}K", n as f64 / 1024.0),
        n => format!("{n}B"),
    }
}

fn record_row(r: &Record) -> Vec<String> {
    let dst = |ip: &str, port: u16| {
        if ip.contains(':') {
            format!("[{ip}]:{port}")
        } else {
            format!("{ip}:{port}")
        }
    };
    let (kind, host, to, detail) = match &r.ev {
        Event::Conn {
            phase,
            proto,
            dst_ip,
            dst_port,
            host,
            up,
            down,
            dur_ms,
            error,
            app,
            ..
        } => {
            let kind = format!(
                "{}-{}",
                match proto {
                    dine_proto::netaudit::Proto::Tcp => "tcp",
                    dine_proto::netaudit::Proto::Udp => "udp",
                },
                match phase {
                    Phase::Open => "open",
                    Phase::Close => "close",
                }
            );
            let detail = match phase {
                Phase::Open => String::new(),
                Phase::Close => {
                    let mut d = format!("up {} down {} {}ms", bytes(*up), bytes(*down), dur_ms);
                    if let Some(a) = app {
                        d.push_str(&format!(
                            " {}",
                            serde_json::to_value(a)
                                .ok()
                                .and_then(|v| v.as_str().map(String::from))
                                .unwrap_or_default()
                        ));
                    }
                    if let Some(e) = error {
                        d.push_str(&format!(" error: {e}"));
                    }
                    d
                }
            };
            (
                kind,
                host.clone().unwrap_or_default(),
                dst(dst_ip, *dst_port),
                detail,
            )
        }
        Event::Http {
            host,
            dst_ip,
            dst_port,
            method,
            path,
            status,
            up,
            down,
            dur_ms,
            credential,
            via,
            ..
        } => {
            let mut d = format!(
                "{method} {path} {} up {} down {} {dur_ms}ms via {via}",
                status.map_or("-".into(), |s| s.to_string()),
                bytes(*up),
                bytes(*down)
            );
            if let Some(c) = credential {
                d.push_str(&format!(" cred {c}"));
            }
            let to = if dst_ip.is_empty() {
                String::new()
            } else {
                dst(dst_ip, *dst_port)
            };
            ("http".into(), host.clone(), to, d)
        }
        Event::Dns {
            qname,
            qtype,
            rcode,
            answers,
            ..
        } => (
            "dns".into(),
            qname.clone(),
            String::new(),
            format!("{qtype} {rcode} {}", answers.join(" ")),
        ),
        Event::Blocked {
            host,
            dst_ip,
            dst_port,
            method,
            path,
            credential,
            reason,
            by,
        } => {
            let to = match (dst_ip, dst_port) {
                (Some(ip), Some(p)) => dst(ip, *p),
                (Some(ip), None) => ip.clone(),
                _ => String::new(),
            };
            let mut d = format!("{reason} (by {by})");
            if let (Some(m), Some(p)) = (method, path) {
                d = format!("{m} {p}: {d}");
            }
            if let Some(c) = credential {
                d.push_str(&format!(" cred {c}"));
            }
            ("blocked".into(), host.clone().unwrap_or_default(), to, d)
        }
        _ => ("meta".into(), String::new(), String::new(), String::new()),
    };
    vec![
        time(r.at_ms),
        r.sandbox.clone(),
        r.owner.clone(),
        kind,
        host,
        to,
        detail,
    ]
}

fn summary_row(s: &SummaryRow) -> Vec<String> {
    vec![
        time(s.hour_ms)[..13].to_string() + ":00",
        s.sandbox.clone(),
        s.owner.clone(),
        s.host.clone(),
        s.requests.to_string(),
        s.conns.to_string(),
        s.dns.to_string(),
        s.blocked.to_string(),
        bytes(s.up),
        bytes(s.down),
        s.credentials.join(","),
    ]
}

/// The verify answer as the terminal shows it; the exit is a failure when
/// anything is wrong.
pub fn render_verified(r: Response) -> anyhow::Result<(String, bool)> {
    let v = match r {
        Response::NetVerified { report } => report,
        Response::Error { message } => anyhow::bail!(message),
        other => anyhow::bail!("unexpected answer: {other:?}"),
    };
    let mut out = format!(
        "{} records in {} files, {} chains; {} records lost (counted)\n",
        v.records, v.files, v.chains, v.lost
    );
    if v.unchecked > 0 {
        out.push_str(&format!(
            "{} keyed lines not checked: this dined does not hold the chains' key\n",
            v.unchecked
        ));
    }
    if v.faults.is_empty() {
        out.push_str("Every chain is whole.\n");
    }
    for (file, line, why) in &v.faults {
        out.push_str(&format!("{file}:{line}: {why}\n"));
    }
    Ok((out, v.faults.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dine_proto::netaudit::{Part, Proto};

    const NOW: u64 = 1_795_910_400_000; // 2026-11-29T00:00:00Z

    #[test]
    fn ages_and_times_both_work() {
        assert_eq!(parse_time("2h", NOW).unwrap(), NOW - 7_200_000);
        assert_eq!(parse_time("30m", NOW).unwrap(), NOW - 1_800_000);
        assert_eq!(parse_time("7d", NOW).unwrap(), NOW - 7 * 86_400_000);
        assert_eq!(parse_time("2026-11-29T00:00:00Z", 0).unwrap(), NOW);
        assert!(parse_time("yesterday", NOW).is_err());
    }

    #[test]
    fn flags_become_the_query() {
        let a = NetArgs {
            sandbox: Some("abcd1234".into()),
            host: Some("api.github.com".into()),
            since: Some("1h".into()),
            blocked: true,
            summary: true,
            fleet: true,
            ..NetArgs::default()
        };
        let Request::NetAudit {
            query,
            summary,
            fleet,
        } = a.request(NOW).unwrap()
        else {
            panic!()
        };
        assert!(summary && fleet);
        assert_eq!(query.sandbox.as_deref(), Some("abcd1234"));
        assert_eq!(query.since_ms, Some(NOW - 3_600_000));
        assert!(query.blocked_only);
    }

    fn conn_close() -> Record {
        Record {
            at_ms: NOW,
            sandbox: "abcd1234".into(),
            owner: "alice@example.com".into(),
            ev: Event::Conn {
                id: 1,
                phase: Phase::Close,
                proto: Proto::Tcp,
                dst_ip: "192.0.2.1".into(),
                dst_port: 443,
                host: Some("api.github.com".into()),
                host_from: None,
                app: Some(dine_proto::netaudit::App::Tls),
                up: 2048,
                down: 10,
                start_ms: NOW,
                dur_ms: 12,
                error: None,
            },
        }
    }

    #[test]
    fn records_print_as_an_aligned_table() {
        let r = Response::NetAudit {
            parts: vec![Part {
                machine: "m1".into(),
                records: vec![conn_close()],
                lost: 3,
                ..Part::default()
            }],
        };
        let out = render(r, false).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert!(lines[0].starts_with("TIME"), "{out}");
        let col = lines[0].find("HOST").unwrap();
        assert_eq!(&lines[1][col..col + 14], "api.github.com", "{out}");
        assert!(lines[1].contains("192.0.2.1:443"));
        assert!(lines[1].contains("up 2.0K down 10B 12ms tls"), "{out}");
        assert!(out.contains("3 records could not be written"));
    }

    #[test]
    fn a_fleet_answer_names_each_machine_and_one_that_failed() {
        let r = Response::NetAudit {
            parts: vec![
                Part {
                    machine: "m1".into(),
                    records: vec![conn_close()],
                    ..Part::default()
                },
                Part {
                    machine: "m2".into(),
                    error: Some("did not answer".into()),
                    ..Part::default()
                },
            ],
        };
        let out = render(r, false).unwrap();
        assert!(out.starts_with("MACHINE"), "{out}");
        assert!(out.contains("m2: no answer: did not answer"));
    }

    #[test]
    fn a_summary_prints_counts_per_hour() {
        let rows = dine_proto::netaudit::summarize(&[conn_close()]);
        let out = render(
            Response::NetAudit {
                parts: vec![Part {
                    machine: "m1".into(),
                    rows,
                    ..Part::default()
                }],
            },
            true,
        )
        .unwrap();
        assert!(out.contains("2026-11-29 00:00"), "{out}");
        assert!(out.lines().nth(1).unwrap().contains("api.github.com"));
    }
}
