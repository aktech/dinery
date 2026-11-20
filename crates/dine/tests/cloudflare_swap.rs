//! A Cloudflare API token reaches Cloudflare and nothing else. A sandbox
//! granted it holds only a placeholder in CLOUDFLARE_API_TOKEN. msb is
//! given no rule for api.cloudflare.com: dine's API guard puts the real
//! token in the Authorization header of requests there
//! (`policy::guard_swaps`, `crate::api_guard`), and msb follows the rest of
//! the `--secret` and `--env` flags dine generates (`policy::secret_args`).
//! Neither is needed here: a small proxy applies both exactly as given, in
//! front of a fake Cloudflare that records every request. curl, and wrangler when
//! DINE_TEST_WRANGLER names one, run with only what a sandbox would hold.

use dine::policy::{apply, secret_args};
use dine::vault::Credential;
use dine_proto::{Policy, PolicyChange};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

const ZONE: &str = "023e105f4ecef8ad9ca31a8372d0c353";
const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
const WORKER: &str = "hello-dine";
/// The header the proxy marks what it forwards with.
const VIA: &str = "X-Via-Test-Proxy";

fn random_token() -> String {
    let mut b = [0u8; 20];
    getrandom::fill(&mut b).unwrap();
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A Cloudflare API token as the vault holds it.
fn cloudflare(token: &str) -> Credential {
    Credential {
        name: "cloudflare".into(),
        env: "CLOUDFLARE_API_TOKEN".into(),
        hosts: vec!["api.cloudflare.com".into()],
        headers: vec!["Authorization".into()],
        value: token.into(),
        ..Default::default()
    }
}

/// One `--secret` flag, read back.
#[derive(Debug, Clone)]
struct Secret {
    name: String,
    hosts: Vec<String>,
    /// Empty: every header.
    headers: Vec<String>,
    passthrough: Vec<String>,
}

/// What msb is given for a sandbox: its secrets, its variables and the
/// secrets' real values (msb's own environment).
#[derive(Clone)]
struct Rules {
    secrets: Vec<Secret>,
    env: Vec<(String, String)>,
    values: HashMap<String, String>,
}

fn list(v: &str) -> Vec<String> {
    let v = v
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(v);
    v.split(',').map(str::to_owned).collect()
}

/// `a=[x,y],b=z` split at the commas outside brackets.
fn options(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (vec![], 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// The rules dine gives a sandbox granted `c`. A flag or option this
/// proxy does not apply fails the test instead of being ignored.
fn rules_for(c: Credential) -> Rules {
    let p = apply(
        &Policy::default(),
        &PolicyChange::Grant {
            credential: c.name.clone(),
        },
    )
    .unwrap();
    let (args, values) = secret_args(&p, std::slice::from_ref(&c)).unwrap();
    let mut rules = Rules {
        secrets: vec![],
        env: vec![],
        values: values.into_iter().collect(),
    };
    for pair in args.chunks(2) {
        match pair[0].as_str() {
            "--secret" => {
                let (spec, hosts) = pair[1].rsplit_once('@').unwrap();
                let (name, opts) = spec.split_once(':').unwrap();
                let mut s = Secret {
                    name: name.into(),
                    hosts: hosts.split(',').map(str::to_owned).collect(),
                    headers: vec![],
                    passthrough: vec![],
                };
                for opt in options(opts) {
                    match opt.split_once('=').unwrap() {
                        ("headers", "*") => s.headers.clear(),
                        ("headers", v) => s.headers = list(v),
                        ("passthrough", v) => s.passthrough = list(v),
                        other => panic!("an msb option the proxy does not apply: {other:?}"),
                    }
                }
                rules.secrets.push(s);
            }
            "--env" => {
                let (var, value) = pair[1].split_once('=').unwrap();
                rules.env.push((var.into(), value.into()));
            }
            other => panic!("an msb flag the proxy does not apply: {other}"),
        }
    }
    assert!(
        rules
            .secrets
            .iter()
            .all(|s| !s.hosts.iter().any(|h| dine::api_guard::guarded(h))),
        "msb is given a guarded host: {:?}",
        rules.secrets
    );
    // What dine's API guard puts in, as one more rule of the proxy's.
    for g in dine::policy::guard_swaps(&p, &[c]).unwrap() {
        let name = g.placeholder.trim_start_matches("$MSB_").to_owned();
        rules.values.insert(name.clone(), g.real);
        rules.secrets.push(Secret {
            name,
            hosts: vec![g.host],
            headers: vec!["Authorization".into()],
            passthrough: vec!["*".into()],
        });
    }
    rules
}

/// The request's head with every placeholder msb would swap swapped, or
/// `None` where msb refuses it.
fn swap(head: &str, host: &str, rules: &Rules) -> Option<String> {
    let mut lines = head.split("\r\n");
    let mut out = vec![lines.next().unwrap().to_owned()];
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            out.push(line.to_owned());
            continue;
        };
        let mut value = value.to_owned();
        for s in &rules.secrets {
            let placeholder = format!("$MSB_{}", s.name);
            if !value.contains(&placeholder) {
                continue;
            }
            let header = s.headers.is_empty()
                || s.headers
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case(name.trim()));
            if header && s.hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
                value = value.replace(&placeholder, &rules.values[&s.name]);
            } else if !s.passthrough.iter().any(|p| p == "*" || p == host) {
                return None;
            }
        }
        out.push(format!("{name}:{value}"));
    }
    Some(out.join("\r\n"))
}

/// Reads up to and without the blank line ending a request's head, a byte
/// at a time so nothing after it is taken.
fn read_head(s: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut b = [0u8];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).ok()? == 0 {
            return None;
        }
        head.push(b[0]);
    }
    head.truncate(head.len() - 4);
    String::from_utf8(head).ok()
}

/// The host of `authority` (`host[:port]`), and whether it is port 80.
fn host_of(authority: &str) -> (String, bool) {
    match authority.rsplit_once(':') {
        Some((h, port)) => (h.to_ascii_lowercase(), port == "80"),
        None => (authority.to_ascii_lowercase(), true),
    }
}

/// A proxy for plain HTTP, both forms: `CONNECT host:80` then the request,
/// or a request in absolute form. Every host it is asked for is the fake
/// Cloudflare at `upstream`; the destination host decides the swap.
fn proxy(rules: Rules, upstream: SocketAddr) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let rules = Arc::new(rules);
    std::thread::spawn(move || {
        for client in l.incoming().flatten() {
            let rules = rules.clone();
            std::thread::spawn(move || relay(client, &rules, upstream));
        }
    });
    addr
}

fn relay(mut client: TcpStream, rules: &Rules, upstream: SocketAddr) {
    let Some(head) = read_head(&mut client) else {
        return;
    };
    let first = head.lines().next().unwrap_or_default().to_owned();
    let mut parts = first.split(' ');
    let (method, target, version) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let refuse = |mut c: &TcpStream| {
        let _ = c
            .write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    };
    let (host, head) = if method == "CONNECT" {
        let (host, plain) = host_of(target);
        // TLS would need msb's certificate authority: only plain HTTP here.
        if !plain {
            return refuse(&client);
        }
        let _ = client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
        let Some(inner) = read_head(&mut client) else {
            return;
        };
        (host, inner)
    } else {
        let rest = target.strip_prefix("http://").unwrap_or_default();
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, _) = host_of(authority);
        let rest_of_head = head.split_once("\r\n").map_or("", |(_, r)| r);
        (
            host,
            format!("{method} /{path} {version}\r\n{rest_of_head}"),
        )
    };
    let Some(head) = swap(&head, &host, rules) else {
        return refuse(&client);
    };
    let mut up = TcpStream::connect(upstream).unwrap();
    up.write_all(format!("{head}\r\n{VIA}: 1\r\n\r\n").as_bytes())
        .unwrap();
    let (mut from_client, mut to_up) = (client.try_clone().unwrap(), up.try_clone().unwrap());
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut from_client, &mut to_up);
    });
    let _ = std::io::copy(&mut up, &mut client);
    let _ = client.shutdown(std::net::Shutdown::Both);
}

/// One request as the fake Cloudflare received it.
#[derive(Clone)]
struct Seen {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl std::fmt::Debug for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let body = String::from_utf8_lossy(&self.body);
        let body: String = body.chars().take(300).collect();
        write!(f, "{} {} {:?} {body}", self.method, self.path, self.headers)
    }
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn read_body(s: &mut TcpStream, headers: &[(String, String)]) -> Vec<u8> {
    let get = |n: &str| {
        headers
            .iter()
            .find(|(h, _)| h.eq_ignore_ascii_case(n))
            .map(|(_, v)| v.to_ascii_lowercase())
    };
    if let Some(n) = get("content-length") {
        let mut body = vec![0; n.parse().unwrap()];
        s.read_exact(&mut body).unwrap();
        return body;
    }
    if get("transfer-encoding").as_deref() != Some("chunked") {
        return vec![];
    }
    let mut body = vec![];
    loop {
        let mut line = Vec::new();
        let mut b = [0u8];
        while !line.ends_with(b"\r\n") {
            s.read_exact(&mut b).unwrap();
            line.push(b[0]);
        }
        let size = String::from_utf8_lossy(&line[..line.len() - 2]);
        let size = usize::from_str_radix(size.split(';').next().unwrap().trim(), 16).unwrap();
        let mut chunk = vec![0; size + 2];
        s.read_exact(&mut chunk).unwrap();
        if size == 0 {
            return body;
        }
        body.extend_from_slice(&chunk[..size]);
    }
}

/// The Cloudflare API's envelope around `result`.
fn ok(result: serde_json::Value) -> (u16, serde_json::Value) {
    (
        200,
        serde_json::json!({"success": true, "errors": [], "messages": [], "result": result}),
    )
}

/// What the fake Cloudflare answers: the DNS records API, and what
/// `wrangler deploy` of a new Worker with no routes asks.
fn answer(s: &Seen) -> (u16, serde_json::Value) {
    let path = s.path.split('?').next().unwrap();
    let zone = format!("/client/v4/zones/{ZONE}/dns_records");
    let scripts = format!("/client/v4/accounts/{ACCOUNT}/workers/scripts/{WORKER}");
    if s.header("Host") != Some("api.cloudflare.com") {
        return ok(serde_json::json!({}));
    }
    match (s.method.as_str(), path) {
        ("POST", p) if p == zone => {
            let asked: serde_json::Value = serde_json::from_slice(&s.body).unwrap();
            let mut record = asked.clone();
            record["id"] = "rec-1".into();
            ok(record)
        }
        ("DELETE", p) if p == format!("{zone}/rec-1") => ok(serde_json::json!({"id": "rec-1"})),
        ("PUT", p) if p == scripts => ok(serde_json::json!({
            "id": WORKER,
            "etag": "e1",
            "deployment_id": "dep-1",
            "pipeline_hash": null,
            "startup_time_ms": 1,
        })),
        ("GET", p) if p == format!("/client/v4/accounts/{ACCOUNT}/workers/workers/{WORKER}") => {
            ok(serde_json::json!({
                "id": WORKER,
                "name": WORKER,
                "subdomain": {"enabled": false, "previews_enabled": false},
            }))
        }
        // workers_dev = false: wrangler turns workers.dev off.
        ("POST", p) if p == format!("{scripts}/subdomain") => {
            ok(serde_json::json!({"enabled": false, "previews_enabled": false}))
        }
        _ => (
            404,
            serde_json::json!({"success": false, "errors": [{"code": 10007, "message": "not found"}], "messages": [], "result": null}),
        ),
    }
}

/// The fake Cloudflare. It closes each connection after its answer, so
/// every request comes through the proxy's swap on its own.
fn fake_cloudflare() -> (SocketAddr, Arc<Mutex<Vec<Seen>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let Some(head) = read_head(&mut s) else {
                continue;
            };
            let mut lines = head.split("\r\n");
            let mut first = lines.next().unwrap().split(' ');
            let (method, path) = (
                first.next().unwrap().to_owned(),
                first.next().unwrap().to_owned(),
            );
            let headers: Vec<(String, String)> = lines
                .filter_map(|l| l.split_once(':'))
                .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
                .collect();
            let body = read_body(&mut s, &headers);
            let req = Seen {
                method,
                path,
                headers,
                body,
            };
            let (status, json) = answer(&req);
            // Other tests on this machine probe local ports too.
            if req.header(VIA).is_some() {
                log.lock().unwrap().push(req);
            }
            let json = json.to_string();
            let _ = s.write_all(
                format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{json}",
                    json.len()
                )
                .as_bytes(),
            );
        }
    });
    (addr, seen)
}

/// A fresh directory for one run's home and files.
fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("dine-cf-{name}-{}", random_token()));
    std::fs::create_dir_all(d.join("home")).unwrap();
    d
}

/// A command with only what a sandbox would hold: PATH, a home, the
/// variables msb gives the sandbox, and `extra`.
fn sandboxed(program: &Path, dir: &Path, rules: &Rules, extra: &[(&str, String)]) -> Command {
    let mut c = Command::new(program);
    c.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir.join("home"))
        .envs(rules.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .envs(extra.iter().map(|(k, v)| (*k, v.as_str())))
        .current_dir(dir);
    c
}

/// Every file under `dir` holding `needle`.
fn files_holding(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let mut hits = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (p, t) = (e.path(), e.file_type().unwrap());
            if t.is_dir() {
                stack.push(p);
            } else if t.is_file()
                && std::fs::read(&p)
                    .unwrap_or_default()
                    .windows(needle.len())
                    .any(|w| w == needle.as_bytes())
            {
                hits.push(p);
            }
        }
    }
    hits
}

/// Nothing the command was given, printed or wrote holds `token`.
fn kept_out(c: &Command, out: &std::process::Output, dir: &Path, token: &str) {
    for (k, v) in c.get_envs() {
        let v = v.unwrap_or_default().to_string_lossy();
        assert!(!v.contains(token), "the real token is in {k:?}");
    }
    for a in c.get_args() {
        assert!(
            !a.to_string_lossy().contains(token),
            "the real token is an argument"
        );
    }
    let printed = [&out.stdout[..], &out.stderr[..]].concat();
    assert!(
        !String::from_utf8_lossy(&printed).contains(token),
        "printed the real token"
    );
    let files = files_holding(dir, token);
    assert!(files.is_empty(), "the real token is in {files:?}");
}

fn placeholder(rules: &Rules) -> String {
    let (_, p) = rules
        .env
        .iter()
        .find(|(k, _)| k == "CLOUDFLARE_API_TOKEN")
        .expect("CLOUDFLARE_API_TOKEN is given to the sandbox");
    p.clone()
}

#[test]
fn the_token_is_swapped_into_the_authorization_header_for_api_cloudflare_com_only() {
    let token = random_token();
    let rules = rules_for(cloudflare(&token));
    // One secret, for exactly the Cloudflare API and its Authorization
    // header; the sandbox's variable holds its placeholder.
    assert_eq!(rules.secrets.len(), 1, "{:?}", rules.secrets);
    let s = &rules.secrets[0];
    assert_eq!(s.hosts, ["api.cloudflare.com"]);
    assert_eq!(s.headers, ["Authorization"]);
    assert_eq!(placeholder(&rules), format!("$MSB_{}", s.name));
    assert_eq!(rules.values[&s.name], token);

    let (cf, seen) = fake_cloudflare();
    let px = proxy(rules.clone(), cf);
    let dir = scratch("curl");
    let curl = |args: &[&str]| {
        let script = format!(
            "curl -sS --fail-with-body -x http://{px} -H \"Authorization: Bearer $CLOUDFLARE_API_TOKEN\" {}",
            args.join(" ")
        );
        let mut c = sandboxed(Path::new("sh"), &dir, &rules, &[]);
        c.args(["-c", &script]);
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "{script}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        kept_out(&c, &out, &dir, &token);
        String::from_utf8(out.stdout).unwrap()
    };
    let api = "http://api.cloudflare.com/client/v4";
    // Create, in absolute form; the placeholder in a header msb does not
    // swap goes as it is.
    let created = curl(&[
        "-H 'Content-Type: application/json'",
        "-H \"X-Also: $CLOUDFLARE_API_TOKEN\"",
        &format!(
            "-d '{{\"type\":\"A\",\"name\":\"www.example.com\",\"content\":\"192.0.2.1\",\"ttl\":1}}' {api}/zones/{ZONE}/dns_records"
        ),
    ]);
    let id = serde_json::from_str::<serde_json::Value>(&created).unwrap()["result"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Delete, through a tunnel.
    let deleted = curl(&[
        "--proxytunnel",
        "-X DELETE",
        &format!("{api}/zones/{ZONE}/dns_records/{id}"),
    ]);
    assert!(deleted.contains("\"success\":true"), "{deleted}");
    // Another host gets the placeholder, never the token.
    curl(&["http://api.example.com/"]);

    let seen = seen.lock().unwrap().clone();
    let real = format!("Bearer {token}");
    let ph = placeholder(&rules);
    assert_eq!(seen.len(), 3, "{seen:#?}");
    let (create, delete, other) = (&seen[0], &seen[1], &seen[2]);
    assert_eq!(
        (create.method.as_str(), create.path.as_str()),
        (
            "POST",
            format!("/client/v4/zones/{ZONE}/dns_records").as_str()
        )
    );
    assert_eq!(create.header("Authorization"), Some(real.as_str()));
    assert_eq!(create.header("X-Also"), Some(ph.as_str()));
    assert_eq!(
        (delete.method.as_str(), delete.path.as_str()),
        (
            "DELETE",
            format!("/client/v4/zones/{ZONE}/dns_records/rec-1").as_str()
        )
    );
    assert_eq!(delete.header("Authorization"), Some(real.as_str()));
    assert_eq!(other.header("Host"), Some("api.example.com"));
    assert_eq!(
        other.header("Authorization"),
        Some(format!("Bearer {ph}").as_str())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// With DINE_TEST_WRANGLER set to a wrangler binary, `wrangler deploy`
/// uploads the fixture Worker to the fake Cloudflare with only the
/// placeholder, and Cloudflare gets the real token.
#[test]
fn wrangler_deploys_with_only_the_placeholder() {
    let Some(wrangler) = std::env::var_os("DINE_TEST_WRANGLER") else {
        eprintln!("skipped: set DINE_TEST_WRANGLER to a wrangler binary to run wrangler deploy");
        return;
    };
    let token = random_token();
    let (cf, seen) = fake_cloudflare();
    let rules = rules_for(cloudflare(&token));
    let px = proxy(rules.clone(), cf);
    let dir = scratch("wrangler");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cloudflare-worker");
    for f in ["wrangler.toml", "index.js"] {
        std::fs::copy(fixture.join(f), dir.join(f)).unwrap();
    }
    let proxy_url = format!("http://{px}");
    let mut c = sandboxed(
        Path::new(&wrangler),
        &dir,
        &rules,
        &[
            (
                "CLOUDFLARE_API_BASE_URL",
                "http://api.cloudflare.com/client/v4".into(),
            ),
            ("HTTPS_PROXY", proxy_url.clone()),
            ("HTTP_PROXY", proxy_url),
            ("WRANGLER_SEND_METRICS", "false".into()),
            // Its debug log records each request's headers, placeholder and all.
            ("WRANGLER_LOG", "debug".into()),
            ("WRANGLER_LOG_SANITIZE", "false".into()),
            ("CI", "1".into()),
        ],
    );
    c.arg("deploy");
    let out = c.output().unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let seen = seen.lock().unwrap().clone();
    assert!(out.status.success(), "{printed}\n{seen:#?}");
    // Its debug log is among the files searched.
    let logs = dir.join("home/.config/.wrangler/logs");
    assert!(
        std::fs::read_dir(&logs).is_ok_and(|mut d| d.next().is_some()),
        "no log in {}",
        logs.display()
    );
    kept_out(&c, &out, &dir, &token);

    let upload = seen
        .iter()
        .find(|s| {
            s.method == "PUT"
                && s.path.starts_with(&format!(
                    "/client/v4/accounts/{ACCOUNT}/workers/scripts/{WORKER}"
                ))
        })
        .unwrap_or_else(|| panic!("no upload: {seen:#?}"));
    let body = String::from_utf8_lossy(&upload.body);
    assert!(body.contains("hello from a dine sandbox"), "{body}");
    let real = format!("Bearer {token}");
    for s in &seen {
        assert_eq!(s.header("Host"), Some("api.cloudflare.com"), "{s:?}");
        assert_eq!(
            s.header("Authorization"),
            Some(real.as_str()),
            "{} {}",
            s.method,
            s.path
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
