//! Database credentials through a real dined and `dine db`: a Postgres
//! added with its password on standard input, kept sealed on the control
//! plane, listed with where it is, the network it lives in and its guard,
//! changed, tested from a machine on its network against a real
//! PostgreSQL (tests/pg), and removed. The password is in no file dined
//! keeps and in no answer.

use crate::common;
use crate::pg;
use common::fake::World;
use dine_proto::{CredentialInfo, Request, Response};
use std::path::Path;

async fn databases(w: &World) -> Vec<CredentialInfo> {
    match w.d.request(Request::CredList).await {
        Response::Credentials { credentials } => {
            credentials.into_iter().filter(|c| c.db.is_some()).collect()
        }
        other => panic!("{other:?}\n{}", w.d.log()),
    }
}

fn anywhere(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            anywhere(&p, needle)
        } else {
            std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
        }
    })
}

fn run(w: &World, args: &[&str], stdin: &str) -> Result<String, String> {
    let o = w.d.run(args, stdin);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    match o.status.success() {
        true => Ok(out),
        false => Err(format!("{out}{}", String::from_utf8_lossy(&o.stderr))),
    }
}

const PASSWORD: &str = "warehouse-real-password-91ce";

#[tokio::test]
async fn a_database_is_kept_sealed_listed_changed_and_removed() {
    let w = World::start();
    let ca = w.d.home.join("ca.pem");
    std::fs::write(
        &ca,
        "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n",
    )
    .unwrap();
    let added = run(
        &w,
        &[
            "db",
            "add",
            "warehouse",
            "--host",
            "10.20.0.1",
            "--database",
            "analytics",
            "--user",
            "reader",
            "--network",
            "wg-ops",
            "--tls-name",
            "db.example.com",
            "--ca",
            ca.to_str().unwrap(),
            "--tag",
            "finance",
        ],
        &format!("{PASSWORD}\n"),
    )
    .unwrap();
    assert!(added.contains("warehouse"), "{added}");
    let got = databases(&w).await;
    assert_eq!(got.len(), 1, "{got:?}");
    let d = got[0].db.as_ref().unwrap();
    assert_eq!(
        (
            d.engine.as_str(),
            d.host.as_str(),
            d.port,
            d.database.as_str(),
            d.user.as_str()
        ),
        ("postgres", "10.20.0.1", 5432, "analytics", "reader")
    );
    assert_eq!(d.network, "wg-ops");
    assert_eq!(d.sslmode, "verify-full", "TLS checked by default");
    assert_eq!(d.tls_name.as_deref(), Some("db.example.com"));
    assert!(d.read_only, "read-only unless asked");
    assert_eq!(got[0].tags, ["finance"]);
    assert!(!got[0].grant_by_default);

    let ls = run(&w, &["db", "ls"], "").unwrap();
    assert!(
        ls.contains("warehouse")
            && ls.contains("reader@10.20.0.1:5432/analytics")
            && ls.contains("wg-ops")
            && ls.contains("read-only"),
        "{ls}"
    );

    run(
        &w,
        &[
            "db",
            "guard",
            "warehouse",
            "--read-write",
            "--statement-timeout",
            "30",
        ],
        "",
    )
    .unwrap();
    let d = databases(&w).await[0].db.clone().unwrap();
    assert!(!d.read_only);
    assert_eq!(d.statement_timeout_ms, Some(30_000));

    assert!(
        !anywhere(&w.d.home, PASSWORD.as_bytes()),
        "the password is sealed"
    );
    let shown = format!("{:?}", databases(&w).await);
    assert!(!shown.contains(PASSWORD));

    run(&w, &["db", "rm", "warehouse"], "").unwrap();
    assert!(databases(&w).await.is_empty());
}

#[tokio::test]
async fn a_database_dine_cannot_use_safely_is_refused() {
    let w = World::start();
    let add = |args: &[&str]| {
        let mut a = vec![
            "db",
            "add",
            "x",
            "--database",
            "d",
            "--user",
            "u",
            "--network",
            "wg-ops",
        ];
        a.extend(args);
        run(&w, &a, "pw\n")
    };
    // Plain TCP only to a private address: a database on the open
    // internet must use TLS.
    let e = add(&["--host", "db.example.com", "--sslmode", "disable"]).unwrap_err();
    assert!(e.contains("private"), "{e}");
    add(&["--host", "10.20.0.1", "--sslmode", "disable"]).unwrap();
    for (args, why) in [
        (&["--host", "a b"][..], "host"),
        (&["--host", "10.20.0.1", "--port", "0"], "port"),
        (&["--host", "10.20.0.1", "--sslmode", "prefer"], "sslmode"),
        (
            &["--host", "10.20.0.1", "--engine", "mysql"],
            "not supported",
        ),
    ] {
        let e = add(args).unwrap_err();
        assert!(e.contains(why), "{args:?}: {e}");
    }
    let e = run(
        &w,
        &[
            "db",
            "add",
            "y",
            "--host",
            "10.0.0.1",
            "--database",
            "d",
            "--user",
            "u",
            "--network",
            "Bad Net",
        ],
        "pw\n",
    )
    .unwrap_err();
    assert!(e.contains("network"), "{e}");
    let e = run(
        &w,
        &[
            "db",
            "add",
            "z",
            "--host",
            "10.0.0.1",
            "--database",
            "d",
            "--user",
            "u",
            "--network",
            "wg-ops",
        ],
        "",
    )
    .unwrap_err();
    assert!(e.contains("password"), "{e}");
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

// `dine db test` logs in from this machine, which must be on the
// database's network, and says what the role may do: a role that can
// write is pointed at a read-only one.
#[tokio::test]
async fn a_database_is_tested_from_a_machine_on_its_network() {
    let pg = pg::Pg::start(false);
    let w = World::start();
    let port = pg.port.to_string();
    for (name, user, pw) in [
        ("reads", "reader", pg::READER_PASSWORD),
        ("writes", "writer", pg::WRITER_PASSWORD),
    ] {
        run(
            &w,
            &[
                "db",
                "add",
                name,
                "--host",
                "127.0.0.1",
                "--port",
                &port,
                "--database",
                "postgres",
                "--user",
                user,
                "--network",
                "lab",
                "--sslmode",
                "disable",
            ],
            &format!("{pw}\n"),
        )
        .unwrap();
    }
    let e = run(&w, &["db", "test", "reads"], "").unwrap_err();
    assert!(e.contains("lab") && e.contains("not on"), "{e}");
    join(&w, "lab:wireguard:10.99.0.0/24").await;
    let ok = run(&w, &["db", "test", "reads"], "").unwrap();
    assert!(
        ok.contains("reader") && ok.contains("PostgreSQL ") && ok.contains("only read"),
        "{ok}"
    );
    let rw = run(&w, &["db", "test", "writes"], "").unwrap();
    assert!(
        rw.contains("can write") && rw.contains("read-only role"),
        "{rw}"
    );
    assert!(!rw.contains(pg::WRITER_PASSWORD));

    run(
        &w,
        &[
            "db",
            "add",
            "wrong",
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
        "nope\n",
    )
    .unwrap();
    let e = run(&w, &["db", "test", "wrong"], "").unwrap_err();
    assert!(e.contains("password authentication failed"), "{e}");
}

fn add(w: &World, name: &str, host: &str, ca: Option<&str>) -> Result<String, String> {
    let mut args = vec![
        "db",
        "add",
        name,
        "--host",
        host,
        "--database",
        "app",
        "--user",
        "reader",
        "--network",
        "wg-ops",
    ];
    if let Some(ca) = ca {
        args.extend(["--ca", ca]);
    }
    run(w, &args, &format!("{PASSWORD}\n"))
}

fn ca_of(got: &[CredentialInfo], name: &str) -> bool {
    got.iter()
        .find(|c| c.name == name)
        .and_then(|c| c.db.as_ref())
        .unwrap_or_else(|| panic!("no {name} in {got:?}"))
        .ca
}

// AWS RDS: the global CA bundle (every region's roots, over 64 KiB) is
// taken from a file, by `--ca rds`, or by itself for an RDS host; a CA
// refused says whether it was too big or held no certificate.
#[tokio::test]
async fn the_rds_ca_bundle_is_taken_and_a_refused_ca_says_why() {
    let w = World::start();
    let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/rds-global-bundle.pem");
    assert!(std::fs::metadata(&bundle).unwrap().len() > 64 * 1024);
    add(&w, "from-file", "10.20.0.1", Some(bundle.to_str().unwrap())).unwrap();
    add(&w, "shortcut", "10.20.0.2", Some("rds")).unwrap();
    add(
        &w,
        "detected",
        "app.c1abcdefghij.eu-west-1.rds.amazonaws.com",
        None,
    )
    .unwrap();
    let got = databases(&w).await;
    for name in ["from-file", "shortcut", "detected"] {
        assert!(ca_of(&got, name), "{name} has no CA");
    }

    let big = w.d.home.join("big.pem");
    let pem = std::fs::read_to_string(&bundle).unwrap();
    std::fs::write(&big, pem.repeat(7)).unwrap();
    let e = add(&w, "big", "10.20.0.3", Some(big.to_str().unwrap())).unwrap_err();
    assert!(e.contains("over 1 MiB"), "{e}");
    let junk = w.d.home.join("junk.pem");
    std::fs::write(&junk, "not a certificate").unwrap();
    let e = add(&w, "junk", "10.20.0.4", Some(junk.to_str().unwrap())).unwrap_err();
    assert!(e.contains("no PEM certificate"), "{e}");
}
