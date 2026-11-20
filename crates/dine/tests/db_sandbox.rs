//! A database granted to a sandbox, through a real dined, the stand-in msb,
//! the real `dine-guest services` and a real PostgreSQL (tests/pg): the
//! sandbox's environment names dined's proxy on 127.0.0.1:7484 with a
//! placeholder of its own; psql there runs as the credential's role with
//! the real password, which is nowhere in the sandbox; a write is refused;
//! each session lands in the sandbox's audit log; another sandbox's
//! placeholder is refused; revoking the database cuts it off; and a
//! machine that is not on the database's network will not start the agent.

use crate::common;
use crate::pg;
use common::fake::World;
use common::guest_bin;
use dine_proto::{PolicyChange, Request, Response, WorkspaceId};
use std::path::Path;
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The guest's 7484, for the next sandbox the stand-in msb starts.
fn next_port(msb: &Path) -> u16 {
    let p = free_port();
    std::fs::write(msb.join("port-7484"), p.to_string()).unwrap();
    p
}

fn env_file(w: &World, ws: &WorkspaceId) -> String {
    std::fs::read_to_string(
        w.msb
            .join("vms")
            .join(ws.sandbox_name())
            .join("fs/etc/profile.d/dine-databases.sh"),
    )
    .unwrap_or_default()
}

/// A variable's value as the sandbox's profile sets it.
fn var(env: &str, name: &str) -> String {
    let line = env
        .lines()
        .find_map(|l| l.strip_prefix(&format!("export {name}=")))
        .unwrap_or_else(|| panic!("no {name} in\n{env}"));
    line.trim_matches('\'').to_owned()
}

async fn ask(port: u16, password: &str, sql: &str) -> Result<String, String> {
    let (password, sql) = (password.to_owned(), sql.to_owned());
    tokio::task::spawn_blocking(move || {
        // The guest side may still be starting: dined holds it open in a loop.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match pg::psql(port, &password, &sql, &[]) {
                Err(e) if e.contains("Connection refused") && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                r => return r,
            }
        }
    })
    .await
    .unwrap()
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

async fn join(w: &World, net: &str) {
    let set = Request::MachineSettingsSet {
        settings: dine_proto::MachineSettings {
            networks: vec![dine_proto::MachineNetwork::parse(net).unwrap()],
            ..Default::default()
        },
    };
    assert!(matches!(
        w.d.request(set).await,
        Response::MachineSettings { .. }
    ));
}

fn add_db(w: &World, pg: &pg::Pg) {
    let port = pg.port.to_string();
    let o = w.d.run(
        &[
            "db",
            "add",
            "warehouse",
            "--host",
            "127.0.0.1",
            "--port",
            &port,
            "--database",
            "postgres",
            "--user",
            "reader",
            "--network",
            "lab",
            "--sslmode",
            "disable",
        ],
        &format!("{}\n", pg::READER_PASSWORD),
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

#[tokio::test]
async fn a_granted_database_works_through_the_sandboxs_own_url_until_revoked() {
    let pg = pg::Pg::start(false);
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    join(&w, "lab:wireguard:10.99.0.0/24").await;
    add_db(&w, &pg);

    let port_a = next_port(&w.msb);
    let a = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "warehouse",
        "hi",
    ]);
    w.wait_running(&a).await;
    let env_a = env_file(&w, &a.workspace);
    assert!(
        !env_a.contains(pg::READER_PASSWORD),
        "the real password is in the sandbox"
    );
    let url = var(&env_a, "DATABASE_URL_WAREHOUSE");
    assert!(
        url.starts_with("postgresql://agent:dine-pg-") && url.contains("@127.0.0.1:7484/warehouse"),
        "{url}"
    );
    assert_eq!(
        var(&env_a, "DATABASE_URL"),
        url,
        "the only database is the default one"
    );
    assert_eq!(var(&env_a, "PGPORT"), "7484");
    let placeholder_a = var(&env_a, "PGPASSWORD");
    assert!(url.contains(&placeholder_a));

    assert_eq!(
        ask(port_a, &placeholder_a, "select current_user")
            .await
            .unwrap(),
        "reader"
    );
    let e = ask(port_a, &placeholder_a, "delete from notes")
        .await
        .unwrap_err();
    assert!(e.contains("read-only"), "{e}");

    let deadline = Instant::now() + Duration::from_secs(10);
    let log = loop {
        let log = audit(&w, &a.workspace).await;
        if log.len() >= 2 || Instant::now() > deadline {
            break log;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(log.len(), 2, "{log:?}");
    assert_eq!(log[0].service, "postgres");
    assert_eq!(log[0].credential, "warehouse");
    assert_eq!(log[0].action, "session");
    assert!(log[0].resource.contains("reader@127.0.0.1"), "{:?}", log[0]);
    assert!(
        log[1]
            .refused
            .as_deref()
            .is_some_and(|r| r.contains("refused 1")),
        "{:?}",
        log[1]
    );

    // Another sandbox with the same database has a placeholder of its own,
    // which this sandbox's proxy refuses.
    let port_b = next_port(&w.msb);
    let b = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "warehouse",
        "hi",
    ]);
    w.wait_running(&b).await;
    let placeholder_b = var(&env_file(&w, &b.workspace), "PGPASSWORD");
    assert_ne!(placeholder_a, placeholder_b);
    assert_eq!(ask(port_b, &placeholder_b, "select 1").await.unwrap(), "1");
    let e = ask(port_a, &placeholder_b, "select 1").await.unwrap_err();
    assert!(e.contains("password authentication failed"), "{e}");

    // Revoked: the sandbox restarts without it and its placeholder works no more.
    let r =
        w.d.request(Request::UpdatePolicy {
            workspace: a.workspace.clone(),
            change: PolicyChange::Revoke {
                credential: "warehouse".into(),
            },
        })
        .await;
    assert!(matches!(r, Response::Ok), "{r:?}");
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let gone = match tokio::task::spawn_blocking({
            let p = placeholder_a.clone();
            move || pg::psql(port_a, &p, "select 1", &[])
        })
        .await
        .unwrap()
        {
            Ok(_) => false,
            Err(e) => {
                e.contains("password authentication failed")
                    || e.contains("refused")
                    || e.contains("closed")
            }
        };
        if gone && !env_file(&w, &a.workspace).contains(&placeholder_a) {
            break;
        }
        assert!(Instant::now() < deadline, "still granted after revoke");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// A machine that is not on the database's network refuses an agent granted
// it, naming the network, instead of starting one that cannot reach it.
#[tokio::test]
async fn an_agent_granted_a_database_starts_only_on_a_machine_on_its_network() {
    let pg = pg::Pg::start(false);
    let w = World::start();
    w.add_credential();
    add_db(&w, &pg);
    let o = w.d.run(
        &[
            "new",
            "--agent",
            "claude",
            "--cred",
            "anthropic",
            "--cred",
            "warehouse",
            "hi",
            "--no-attach",
        ],
        "",
    );
    assert!(!o.status.success());
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(e.contains("warehouse") && e.contains("lab"), "{e}");
    join(&w, "lab:wireguard:10.99.0.0/24").await;
    let id = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "warehouse",
        "hi",
    ]);
    w.wait_running(&id).await;
}

// Changing a database's guard reaches a running sandbox at once: its open
// sessions end and the next one has the new guard, with no restart.
#[tokio::test]
async fn a_changed_guard_reaches_a_running_sandbox() {
    let pg = pg::Pg::start(false);
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    join(&w, "lab:wireguard:10.99.0.0/24").await;
    let port = pg.port.to_string();
    let o = w.d.run(
        &[
            "db",
            "add",
            "notes",
            "--host",
            "127.0.0.1",
            "--port",
            &port,
            "--database",
            "postgres",
            "--user",
            "writer",
            "--network",
            "lab",
            "--sslmode",
            "disable",
        ],
        &format!("{}\n", pg::WRITER_PASSWORD),
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let port_a = next_port(&w.msb);
    let a = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "notes",
        "hi",
    ]);
    w.wait_running(&a).await;
    let placeholder = var(&env_file(&w, &a.workspace), "PGPASSWORD");
    let e = ask(port_a, &placeholder, "insert into notes values (5, 'x')")
        .await
        .unwrap_err();
    assert!(e.contains("read-only"), "{e}");
    let starts = std::fs::read_to_string(w.msb.join("events"))
        .unwrap()
        .matches("start ")
        .count();

    let o = w.d.run(&["db", "guard", "notes", "--read-write"], "");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match ask(port_a, &placeholder, "insert into notes values (5, 'x')").await {
            Ok(_) => break,
            Err(e) => assert!(Instant::now() < deadline, "still read-only: {e}"),
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(pg.admin("select count(*) from notes"), "2");
    let now = std::fs::read_to_string(w.msb.join("events"))
        .unwrap()
        .matches("start ")
        .count();
    assert_eq!(starts, now, "the sandbox restarted");
}

// Two databases in one sandbox: `DATABASE_URL` is the first granted, and
// each has `DATABASE_URL_<NAME>` with a placeholder of its own.
#[tokio::test]
async fn a_sandbox_with_two_databases_gets_a_url_for_each_and_the_first_as_default() {
    let w = World::start_with(vec![
        ("DINE_TEST_GUEST".into(), guest_bin().display().to_string()),
        ("DINE_SANDBOX_MEMORY".into(), "256M".into()),
    ]);
    w.add_credential();
    join(&w, "lab:wireguard:10.99.0.0/24").await;
    for (name, user) in [("warehouse", "reader"), ("scratch", "writer")] {
        let o = w.d.run(
            &[
                "db",
                "add",
                name,
                "--host",
                "127.0.0.1",
                "--port",
                "5432",
                "--database",
                "postgres",
                "--user",
                user,
                "--network",
                "lab",
                "--sslmode",
                "disable",
            ],
            &format!("{}-real-password\n", user),
        );
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
    let a = w.d.new_agent(&[
        "--agent",
        "claude",
        "--cred",
        "anthropic",
        "--cred",
        "warehouse",
        "--cred",
        "scratch",
        "hi",
    ]);
    w.wait_running(&a).await;
    let env = env_file(&w, &a.workspace);
    let warehouse = var(&env, "DATABASE_URL_WAREHOUSE");
    let scratch = var(&env, "DATABASE_URL_SCRATCH");
    assert_ne!(warehouse, scratch);
    assert!(scratch.contains("@127.0.0.1:7484/scratch"), "{scratch}");
    assert_eq!(
        var(&env, "DATABASE_URL"),
        warehouse,
        "the first is the default"
    );
    assert!(
        !env.contains("real-password"),
        "a real password is in the sandbox"
    );
}
