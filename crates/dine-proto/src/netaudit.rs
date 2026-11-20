//! The network audit log: one record for every outbound call a sandbox
//! makes, kept by the machine that runs it (docs/notes/net-audit.md).
//!
//! A record holds where a call went and how it went, never what it
//! carried: no header value, body, cookie, token, query value or
//! credential value. A credential appears by its name only.

use serde::{Deserialize, Serialize};

/// The most records one `NetAudit` answer carries: the newest.
pub const MAX_RECORDS: usize = 5000;

/// Where a sandbox whose traffic is logged sends its DNS questions, over
/// TCP: an address in TEST-NET-1 that no network routes. msb carries the
/// connection through the egress proxy like any other, and the proxy
/// answers it itself, so every question is logged under the sandbox that
/// asked. Inside the sandbox, `dine-guest dns` takes questions on
/// 127.0.0.53:53 and passes them here.
pub const DNS_RELAY: ([u8; 4], u16) = ([192, 0, 2, 53], 7453);

/// The guest's resolv.conf while `dine-guest dns` is its resolver.
pub const GUEST_RESOLV_CONF: &str = "# dine: DNS goes through the host's egress proxy (dine-guest dns)\nnameserver 127.0.0.53\noptions edns0 trust-ad\n";

/// One logged event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Unix milliseconds: when it happened (a connection's end for its close).
    pub at_ms: u64,
    /// The workspace id of the sandbox, or `""` for one dine cannot name.
    #[serde(default)]
    pub sandbox: String,
    /// Who the sandbox belongs to: a person's email, or `owner`.
    #[serde(default)]
    pub owner: String,
    #[serde(flatten)]
    pub ev: Event,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// A TCP connection or UDP flow opened or ended.
    Conn {
        /// Ties a connection's open, close and HTTP records together.
        id: u64,
        phase: Phase,
        proto: Proto,
        dst_ip: String,
        dst_port: u16,
        /// The name it was for: TLS SNI, HTTP Host, or the DNS answer the
        /// sandbox looked up for this address.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host_from: Option<HostFrom>,
        /// What it spoke, when dine could tell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<App>,
        /// Bytes from the sandbox, and to it (on `close`).
        #[serde(default)]
        up: u64,
        #[serde(default)]
        down: u64,
        #[serde(default)]
        start_ms: u64,
        #[serde(default)]
        dur_ms: u64,
        /// Why it ended badly (a failed dial, a reset).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// One HTTP request dine read: through its own proxies, or on a
    /// connection it terminated.
    Http {
        #[serde(default)]
        conn: u64,
        host: String,
        #[serde(default)]
        dst_ip: String,
        #[serde(default)]
        dst_port: u16,
        method: String,
        /// The path, query values replaced (`redact_path`).
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<u16>,
        #[serde(default)]
        up: u64,
        #[serde(default)]
        down: u64,
        #[serde(default)]
        dur_ms: u64,
        /// The name of the credential dine put in, if it put one in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<String>,
        /// Which part of dine carried it: `egress`, `aws`, `kubernetes`...
        via: String,
    },
    /// One DNS question the sandbox asked, and the answer.
    Dns {
        qname: String,
        qtype: String,
        /// `NOERROR`, `NXDOMAIN`, `SERVFAIL`..., or `timeout`.
        rcode: String,
        #[serde(default)]
        answers: Vec<String>,
        #[serde(default)]
        dur_ms: u64,
    },
    /// Something dine refused to let out, and why.
    Blocked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dst_ip: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dst_port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        method: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credential: Option<String>,
        reason: String,
        /// What refused it: `egress`, `api-guard`, `aws`, `msb`...
        by: String,
    },
    /// Records a writer could not keep (its queue was full, the disk
    /// refused them): counted, never silently gone.
    Loss { dropped: u64 },
    /// A writer began its chain (`anchors`: the last hash of each other
    /// chain it saw, so a chain removed later shows).
    Open {
        writer: String,
        #[serde(default)]
        anchors: Vec<(String, String)>,
    },
    /// Files removed by retention, with the last hash each held.
    Pruned { files: Vec<(String, String)> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Proto {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostFrom {
    Sni,
    Http,
    Dns,
    Socks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum App {
    Tls,
    Http,
    Dns,
    Other,
}

impl Record {
    /// The host name it was for, if there is one.
    pub fn host(&self) -> Option<&str> {
        match &self.ev {
            Event::Conn { host, .. } | Event::Blocked { host, .. } => host.as_deref(),
            Event::Http { host, .. } => Some(host),
            Event::Dns { qname, .. } => Some(qname),
            _ => None,
        }
    }

    pub fn credential(&self) -> Option<&str> {
        match &self.ev {
            Event::Http { credential, .. } | Event::Blocked { credential, .. } => {
                credential.as_deref()
            }
            _ => None,
        }
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self.ev, Event::Blocked { .. })
    }

    /// A record about the log itself, not a sandbox's traffic.
    pub fn is_meta(&self) -> bool {
        matches!(
            self.ev,
            Event::Loss { .. } | Event::Open { .. } | Event::Pruned { .. }
        )
    }
}

/// Which records to return. Empty fields match everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox: Option<String>,
    /// The sandbox owner's email, or `owner`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// A host name: matches it and its subdomains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until_ms: Option<u64>,
    #[serde(default)]
    pub blocked_only: bool,
    /// Only these kinds (`conn`, `http`, `dns`, `blocked`, `loss`...).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    /// The most records to return, the newest; 0 means `MAX_RECORDS`.
    #[serde(default)]
    pub limit: usize,
}

impl NetQuery {
    pub fn matches(&self, r: &Record) -> bool {
        if let Some(s) = &self.sandbox
            && &r.sandbox != s
        {
            return false;
        }
        if let Some(u) = &self.user
            && !r.owner.eq_ignore_ascii_case(u)
        {
            return false;
        }
        if let Some(h) = &self.host
            && !r.host().is_some_and(|rh| host_matches(rh, h))
        {
            return false;
        }
        if let Some(c) = &self.credential
            && r.credential() != Some(c.as_str())
        {
            return false;
        }
        if self.since_ms.is_some_and(|t| r.at_ms < t) || self.until_ms.is_some_and(|t| r.at_ms >= t)
        {
            return false;
        }
        if self.blocked_only && !r.is_blocked() {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.iter().any(|k| k == kind(&r.ev)) {
            return false;
        }
        true
    }

    pub fn limit(&self) -> usize {
        match self.limit {
            0 => MAX_RECORDS,
            n => n.min(MAX_RECORDS),
        }
    }
}

/// The `kind` an event serializes with.
pub fn kind(ev: &Event) -> &'static str {
    match ev {
        Event::Conn { .. } => "conn",
        Event::Http { .. } => "http",
        Event::Dns { .. } => "dns",
        Event::Blocked { .. } => "blocked",
        Event::Loss { .. } => "loss",
        Event::Open { .. } => "open",
        Event::Pruned { .. } => "pruned",
    }
}

/// Whether `host` is `want` or under it, ignoring case and a final dot.
pub fn host_matches(host: &str, want: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    let w = want.trim_end_matches('.').trim_start_matches("*.");
    let w = w.to_ascii_lowercase();
    h == w || h.ends_with(&format!(".{w}"))
}

/// One row of a summary: what one sandbox did with one host in one hour.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryRow {
    /// The hour's start, Unix milliseconds.
    pub hour_ms: u64,
    pub sandbox: String,
    pub owner: String,
    pub host: String,
    /// HTTP requests dine read.
    pub requests: u64,
    /// Connections and UDP flows ended.
    pub conns: u64,
    pub dns: u64,
    pub blocked: u64,
    pub up: u64,
    pub down: u64,
    /// The credentials used, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credentials: Vec<String>,
}

const HOUR_MS: u64 = 3_600_000;

/// Records grouped by hour, sandbox and host, newest hour first, then the
/// busiest. A connection counts once, at its close.
pub fn summarize<'a>(records: impl IntoIterator<Item = &'a Record>) -> Vec<SummaryRow> {
    let mut s = Summarizer::default();
    records.into_iter().for_each(|r| s.add(r));
    s.rows()
}

/// The most rows a summary holds; the rest are counted under `OTHER_HOSTS`.
pub const MAX_ROWS: usize = 50_000;
pub const OTHER_HOSTS: &str = "(other hosts)";

/// [`summarize`], one record at a time.
#[derive(Default)]
pub struct Summarizer {
    rows: std::collections::BTreeMap<(u64, String, String), SummaryRow>,
}

impl Summarizer {
    pub fn add(&mut self, r: &Record) {
        if r.is_meta() {
            return;
        }
        if let Event::Conn {
            phase: Phase::Open, ..
        } = r.ev
        {
            return;
        }
        let hour = r.at_ms - r.at_ms % HOUR_MS;
        let host = match (&r.ev, r.host()) {
            (_, Some(h)) => h.trim_end_matches('.').to_ascii_lowercase(),
            (Event::Conn { dst_ip, .. }, None) => dst_ip.clone(),
            (Event::Blocked { dst_ip, .. }, None) => dst_ip.clone().unwrap_or_default(),
            _ => String::new(),
        };
        // Names are the sandbox's to choose: past MAX_ROWS rows, a new
        // one is counted under one row for the rest.
        let host = if self.rows.len() >= MAX_ROWS
            && !self
                .rows
                .contains_key(&(hour, r.sandbox.clone(), host.clone()))
        {
            OTHER_HOSTS.to_string()
        } else {
            host
        };
        let row = self
            .rows
            .entry((hour, r.sandbox.clone(), host.clone()))
            .or_insert_with(|| SummaryRow {
                hour_ms: hour,
                sandbox: r.sandbox.clone(),
                owner: r.owner.clone(),
                host,
                ..SummaryRow::default()
            });
        match &r.ev {
            Event::Conn { up, down, .. } => {
                row.conns += 1;
                row.up += up;
                row.down += down;
            }
            Event::Http { credential, .. } => {
                row.requests += 1;
                if let Some(c) = credential
                    && !row.credentials.contains(c)
                {
                    row.credentials.push(c.clone());
                }
            }
            Event::Dns { .. } => row.dns += 1,
            Event::Blocked { .. } => row.blocked += 1,
            _ => {}
        }
    }

    pub fn rows(self) -> Vec<SummaryRow> {
        let mut out: Vec<SummaryRow> = self.rows.into_values().collect();
        out.sort_by(|a, b| {
            b.hour_ms
                .cmp(&a.hour_ms)
                .then((b.requests + b.conns).cmp(&(a.requests + a.conns)))
                .then(a.sandbox.cmp(&b.sandbox))
                .then(a.host.cmp(&b.host))
        });
        out
    }
}

/// One machine's answer to a `NetAudit` request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// The machine's name.
    pub machine: String,
    /// The matching records, oldest first (none for a summary).
    #[serde(default)]
    pub records: Vec<Record>,
    /// More records matched than `records` holds (the oldest left out).
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub rows: Vec<SummaryRow>,
    /// Records the machine's writers lost in the time asked about.
    #[serde(default)]
    pub lost: u64,
    /// Why the machine did not answer, if it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What checking a machine's log found.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verified {
    pub files: usize,
    pub records: u64,
    pub chains: usize,
    /// Each fault: the file, the line (from 1) and what is wrong.
    pub faults: Vec<(String, u64, String)>,
    /// Records lost, from the `loss` records.
    pub lost: u64,
    /// Keyed lines not checked: no key to check them with.
    #[serde(default)]
    pub unchecked: u64,
}

/// What stands in for a value the log never keeps.
pub const REDACTED: &str = "…";

/// The longest path kept; the rest is cut.
const MAX_PATH: usize = 512;

/// `path` as the log keeps it: every query value and fragment replaced,
/// and any path segment that looks like a token (long and random, or
/// holding a `:` secret like a bot token) replaced too. Query keys stay.
pub fn redact_path(path: &str) -> String {
    let path = path.split('#').next().unwrap_or("");
    let (p, query) = match path.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path, None),
    };
    let mut out: String = p
        .split('/')
        .map(|seg| if secret_like(seg) { REDACTED } else { seg })
        .collect::<Vec<_>>()
        .join("/");
    if let Some(q) = query {
        out.push('?');
        let pairs: Vec<String> = q
            .split('&')
            .filter(|kv| !kv.is_empty())
            .map(|kv| {
                let key = kv.split('=').next().unwrap_or("");
                let key = if secret_like(key) { REDACTED } else { key };
                format!("{key}={REDACTED}")
            })
            .collect();
        out.push_str(&pairs.join("&"));
    }
    if out.len() > MAX_PATH {
        let mut cut = MAX_PATH;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
        out.push_str(REDACTED);
    }
    out
}

/// Whether a path segment looks like a secret rather than a name: 20 or
/// more characters mixing letters and digits with no separator a word
/// would have, a placeholder, or a `bot<id>:<token>` style pair.
fn secret_like(seg: &str) -> bool {
    let s = percent_decoded(seg);
    if s.contains("$MSB_") || s.contains(':') && s.len() >= 16 {
        return true;
    }
    if s.len() < 20 {
        return false;
    }
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    let letters = s.bytes().filter(u8::is_ascii_alphabetic).count();
    let upper = s.bytes().filter(u8::is_ascii_uppercase).count();
    // Words and slugs (`all-the-pull-requests`) have no digits; hashes and
    // tokens mix them in.
    digits > 0 && letters > 0 && (digits >= 4 || upper > 0)
}

fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) =
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("x"), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http(at_ms: u64, sandbox: &str, host: &str, cred: Option<&str>) -> Record {
        Record {
            at_ms,
            sandbox: sandbox.into(),
            owner: "alice@example.com".into(),
            ev: Event::Http {
                conn: 1,
                host: host.into(),
                dst_ip: "192.0.2.1".into(),
                dst_port: 443,
                method: "GET".into(),
                path: "/".into(),
                status: Some(200),
                up: 10,
                down: 20,
                dur_ms: 5,
                credential: cred.map(Into::into),
                via: "egress".into(),
            },
        }
    }

    fn close(at_ms: u64, sandbox: &str, host: Option<&str>, up: u64) -> Record {
        Record {
            at_ms,
            sandbox: sandbox.into(),
            owner: "owner".into(),
            ev: Event::Conn {
                id: 7,
                phase: Phase::Close,
                proto: Proto::Tcp,
                dst_ip: "192.0.2.9".into(),
                dst_port: 443,
                host: host.map(Into::into),
                host_from: None,
                app: None,
                up,
                down: 1,
                start_ms: at_ms,
                dur_ms: 0,
                error: None,
            },
        }
    }

    #[test]
    fn query_values_and_fragments_never_survive() {
        assert_eq!(
            redact_path("/repos/o/r/pulls?state=open&access_token=ghp_live#frag"),
            "/repos/o/r/pulls?state=…&access_token=…"
        );
        assert_eq!(redact_path("/a?flag"), "/a?flag=…");
        assert_eq!(redact_path("/plain/path"), "/plain/path");
    }

    #[test]
    fn token_shaped_path_segments_are_replaced_and_names_kept() {
        assert_eq!(
            redact_path("/bot123456:AAHk9xWq2LmZpQr7sTuVwXyZ01234/sendMessage"),
            "/…/sendMessage"
        );
        assert_eq!(
            redact_path("/services/T0001/B0002/Xk29LqPz8RmT4vWs7YuQ1aBc"),
            "/services/T0001/B0002/…"
        );
        assert_eq!(redact_path("/x/%24MSB_DINE_SECRET_00ff"), "/x/…");
        // Ordinary names, versions and short ids stay readable.
        assert_eq!(
            redact_path("/repos/octo/repo/pulls/123/files"),
            "/repos/octo/repo/pulls/123/files"
        );
        assert_eq!(
            redact_path("/v1/messages/count-the-tokens-of-this"),
            "/v1/messages/count-the-tokens-of-this"
        );
    }

    #[test]
    fn a_long_path_is_cut() {
        let long = format!("/{}", "a/".repeat(600));
        let out = redact_path(&long);
        assert!(out.len() <= MAX_PATH + REDACTED.len());
        assert!(out.ends_with(REDACTED));
    }

    #[test]
    fn host_filter_takes_subdomains_not_lookalikes() {
        let q = NetQuery {
            host: Some("github.com".into()),
            ..NetQuery::default()
        };
        assert!(q.matches(&http(1, "w", "api.github.com", None)));
        assert!(q.matches(&http(1, "w", "GitHub.com.", None)));
        assert!(!q.matches(&http(1, "w", "evilgithub.com", None)));
    }

    #[test]
    fn filters_combine() {
        let q = NetQuery {
            sandbox: Some("a".into()),
            credential: Some("gh".into()),
            since_ms: Some(10),
            until_ms: Some(20),
            ..NetQuery::default()
        };
        assert!(q.matches(&http(10, "a", "h", Some("gh"))));
        assert!(
            !q.matches(&http(20, "a", "h", Some("gh"))),
            "until is exclusive"
        );
        assert!(!q.matches(&http(15, "b", "h", Some("gh"))));
        assert!(!q.matches(&http(15, "a", "h", Some("other"))));
        let blocked = NetQuery {
            blocked_only: true,
            ..NetQuery::default()
        };
        assert!(!blocked.matches(&http(1, "a", "h", None)));
    }

    #[test]
    fn summary_counts_each_sandbox_and_host_per_hour() {
        let h = HOUR_MS;
        let recs = vec![
            http(h + 1, "a", "api.github.com", Some("gh")),
            http(h + 2, "a", "API.github.com", Some("gh")),
            http(h + 3, "b", "api.github.com", None),
            close(h + 4, "a", Some("api.github.com"), 100),
            close(2 * h + 1, "a", None, 5),
        ];
        let rows = summarize(&recs);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].hour_ms, 2 * h, "newest hour first");
        assert_eq!(rows[0].host, "192.0.2.9", "no name: the address");
        let a = &rows[1];
        assert_eq!(
            (a.sandbox.as_str(), a.host.as_str()),
            ("a", "api.github.com")
        );
        assert_eq!((a.requests, a.conns, a.up), (2, 1, 100));
        assert_eq!(a.credentials, vec!["gh".to_string()]);
        assert_eq!((rows[2].sandbox.as_str(), rows[2].requests), ("b", 1));
    }

    #[test]
    fn hosts_past_the_row_limit_are_counted_together() {
        let recs: Vec<Record> = (0..MAX_ROWS + 5)
            .map(|i| http(1, "a", &format!("h{i}.example"), None))
            .collect();
        let rows = summarize(&recs);
        assert_eq!(rows.len(), MAX_ROWS + 1);
        let other = rows.iter().find(|r| r.host == OTHER_HOSTS).unwrap();
        assert_eq!(other.requests, 5);
    }

    #[test]
    fn a_record_reads_back_as_written() {
        let r = http(5, "a", "h", Some("gh"));
        let text = serde_json::to_string(&r).unwrap();
        assert!(text.contains(r#""kind":"http""#), "{text}");
        assert_eq!(serde_json::from_str::<Record>(&text).unwrap(), r);
    }
}
