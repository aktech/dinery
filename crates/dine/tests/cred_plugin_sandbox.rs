//! A Redis credential served by the reference plug-in, end to end: a real
//! dined, the stand-in msb, the real `dine-guest services`, the real
//! `dine-redis-plugin` and a real redis-server (`redis`). The owner
//! installs the plug-in and stores the credential with the CLI; the
//! sandbox's profile names the plug-in's port with a placeholder of its
//! own; a client there logs in as the credential's user while the real
//! password is nowhere in the sandbox; each session lands in the audit
//! log; another sandbox's placeholder is refused; and revoking the grant
//! or removing the plug-in ends its sessions.
//!
//! The plug-in runs confined (`dine::confine`): on a machine without
//! Landlock set DINE_TEST_NO_LANDLOCK to run these.

use crate::common;
use crate::redis::{self, Reply, Resp};
use common::fake::World;
use common::guest_bin;
use dine_proto::{PolicyChange, Request, Response, WorkspaceId};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The guest's `port`, for the next sandbox the stand-in msb starts.
fn next_port(msb: &Path, port: u16) -> u16 {
    let p = free_port();
    std::fs::write(msb.join(format!("port-{port}")), p.to_string()).unwrap();
    p
}

fn env_file(w: &World, ws: &WorkspaceId) -> String {
    std::fs::read_to_string(
        w.msb
            .join("vms")
            .join(ws.sandbox_name())
            .join("fs/etc/profile.d/dine-plugins.sh"),
    )
    .unwrap_or_default()
}

fn var(env: &str, name: &str) -> String {
    let line = env
        .lines()
        .find_map(|l| l.strip_prefix(&format!("export {name}=")))
        .unwrap_or_else(|| panic!("no {name} in\n{env}"));
    line.trim_matches('\'').to_owned()
}

/// The placeholder in `redis://agent:PLACEHOLDER@...`.
fn placeholder(url: &str) -> String {
    url.strip_prefix("redis://agent:")
        .and_then(|r| r.split_once('@'))
        .map(|(p, _)| p.to_owned())
        .unwrap_or_else(|| panic!("{url}"))
}

fn world() -> World {
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    w
}

/// Installs the reference Redis plug-in, its upstream the test's Redis.
fn install(w: &World, r: &redis::Redis) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/redis");
    let bin = common::redis_plugin_bin();
    let up = format!("127.0.0.1:{}", r.port);
    let o = w.d.run(
        &[
            "cred-plugin",
            "install",
            &dir.display().to_string(),
            "--exec",
            &bin.display().to_string(),
            "--upstream",
            &up,
        ],
        "",
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn add_cache(w: &World, r: &redis::Redis) {
    let port = r.port.to_string();
    let o = w.d.run(
        &[
            "cred-plugin",
            "add",
            "cache",
            "--plugin",
            "redis",
            "--field",
            "host=127.0.0.1",
            "--field",
            &format!("port={port}"),
            "--field",
            &format!("user={}", redis::AGENT_USER),
        ],
        &format!("{}\n", redis::AGENT_PASS),
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

/// A client on the sandbox's guest port (mapped to `port` on the host):
/// the guest side may still be starting, so connecting is retried.
async fn client(port: u16) -> Resp<TcpStream> {
    tokio::task::spawn_blocking(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match TcpStream::connect(("127.0.0.1", port)) {
                Ok(s) => return Resp::new(s),
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    std::thread::sleep(Duration::from_millis(100))
                }
                Err(e) => panic!("the sandbox's port: {e}"),
            }
        }
    })
    .await
    .unwrap()
}

async fn cmd(c: &mut Resp<TcpStream>, args: &[&str]) -> Reply {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    tokio::task::block_in_place(|| {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        c.cmd(&a)
    })
}

async fn audit(w: &World, ws: &WorkspaceId) -> Vec<dine_proto::audit::Entry> {
    match w
        .d
        .request(Request::SandboxAudit {
            workspace: ws.clone(),
        })
        .await
    {
        Response::Audit { entries } => entries,
        other => panic!("{other:?}"),
    }
}

fn new_agent(w: &World) -> dine_proto::AgentId {
    w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "cache",
        "hi",
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redis_credential_logs_in_through_its_plugin_until_revoked() {
    let r = redis::Redis::start();
    let w = world();
    install(&w, &r);
    add_cache(&w, &r);

    let port_a = next_port(&w.msb, 6379);
    let a = new_agent(&w);
    w.wait_running(&a).await;
    let env_a = env_file(&w, &a.workspace);
    assert!(
        !env_a.contains(redis::AGENT_PASS),
        "the real password is in the sandbox"
    );
    let url = var(&env_a, "REDIS_URL_CACHE");
    assert!(
        url.starts_with("redis://agent:dine-plugin-") && url.ends_with("@127.0.0.1:6379/0"),
        "{url}"
    );
    assert_eq!(var(&env_a, "REDIS_URL"), url, "the only one is the default");
    let ph_a = placeholder(&url);

    let mut c = client(port_a).await;
    assert_eq!(
        cmd(&mut c, &["AUTH", "agent", &ph_a]).await,
        Reply::Simple("OK".into())
    );
    assert_eq!(
        cmd(&mut c, &["ACL", "WHOAMI"]).await,
        Reply::bulk(redis::AGENT_USER)
    );
    assert_eq!(
        cmd(&mut c, &["SET", "k", "v"]).await,
        Reply::Simple("OK".into())
    );
    assert_eq!(cmd(&mut c, &["GET", "k"]).await, Reply::bulk("v"));
    let e = cmd(&mut c, &["CONFIG", "GET", "requirepass"]).await;
    assert!(e.err().contains("not allowed"), "{e:?}");
    assert!(!redis::contains(c.received(), redis::AGENT_PASS));
    drop(c);

    // The session's line, found by what it did: something else on the
    // machine (a port scanner) may have connected too.
    let deadline = Instant::now() + Duration::from_secs(10);
    let s = loop {
        let log = audit(&w, &a.workspace).await;
        if let Some(s) = log.iter().find(|e| e.resource.contains("refused CONFIG")) {
            break s.clone();
        }
        assert!(Instant::now() < deadline, "{log:#?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(s.service, "redis");
    assert_eq!(s.credential, "cache");
    assert_eq!(s.action, "session");
    assert!(
        s.resource.contains(&format!("to 127.0.0.1:{}", r.port)),
        "{s:?}"
    );

    // Another sandbox has a placeholder of its own, which this one refuses.
    let port_b = next_port(&w.msb, 6379);
    let b = new_agent(&w);
    w.wait_running(&b).await;
    let ph_b = placeholder(&var(&env_file(&w, &b.workspace), "REDIS_URL_CACHE"));
    assert_ne!(ph_a, ph_b);
    let mut c = client(port_b).await;
    assert_eq!(
        cmd(&mut c, &["AUTH", "agent", &ph_b]).await,
        Reply::Simple("OK".into())
    );
    let mut c = client(port_a).await;
    let e = cmd(&mut c, &["AUTH", "agent", &ph_b]).await;
    assert!(e.err().starts_with("WRONGPASS"), "{e:?}");

    // Revoked: the plug-in and its sessions end, the placeholder leaves.
    let mut open = client(port_a).await;
    assert_eq!(
        cmd(&mut open, &["AUTH", "agent", &ph_a]).await,
        Reply::Simple("OK".into())
    );
    let r2 =
        w.d.request(Request::UpdatePolicy {
            workspace: a.workspace.clone(),
            change: PolicyChange::Revoke {
                credential: "cache".into(),
            },
        })
        .await;
    assert!(matches!(r2, Response::Ok), "{r2:?}");
    assert!(
        tokio::task::block_in_place(|| open.closed()),
        "a session outlived the revoke"
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    while env_file(&w, &a.workspace).contains(&ph_a) {
        assert!(Instant::now() < deadline, "still granted after revoke");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_the_plugin_ends_its_sessions_and_lists_it_no_more() {
    let r = redis::Redis::start();
    let w = world();
    install(&w, &r);
    add_cache(&w, &r);
    let ls = w.d.run(&["cred-plugin", "ls"], "");
    let text = String::from_utf8_lossy(&ls.stdout);
    assert!(text.contains("redis") && text.contains("6379"), "{text}");

    let port = next_port(&w.msb, 6379);
    let a = new_agent(&w);
    w.wait_running(&a).await;
    let ph = placeholder(&var(&env_file(&w, &a.workspace), "REDIS_URL_CACHE"));
    let mut c = client(port).await;
    assert_eq!(
        cmd(&mut c, &["AUTH", "agent", &ph]).await,
        Reply::Simple("OK".into())
    );

    let o = w.d.run(&["cred-plugin", "rm", "redis"], "");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(
        tokio::task::block_in_place(|| c.closed()),
        "a session outlived the plug-in"
    );
    let ls = w.d.run(&["cred-plugin", "ls"], "");
    assert!(!String::from_utf8_lossy(&ls.stdout).contains("6379"));
    // A credential for a plug-in not installed here is refused by name.
    let o = w.d.run(
        &[
            "cred-plugin",
            "add",
            "other",
            "--plugin",
            "redis",
            "--field",
            "host=h",
        ],
        "x\n",
    );
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("not installed"));
}
