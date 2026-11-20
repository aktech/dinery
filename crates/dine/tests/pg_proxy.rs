//! The Postgres proxy dined runs for a sandbox granted databases, against a
//! real PostgreSQL (tests/pg). A client logs in to the proxy with the
//! placeholder made for its sandbox; the proxy logs in upstream with the
//! real password, which the client never has, and enforces the credential's
//! guard: read-only, a statement timeout. Revoking the grant ends its
//! sessions at once, and each session leaves one record.

use crate::pg;

use dine::pg_proxy::{Grant, Guard, Proxy, Session, SslMode, Tls, Upstream};
use pg::{Pg, Raw, cstr, errors, first_column, msg, psql};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PLACEHOLDER: &str = "dine-pg-placeholder-for-sandbox-a";

fn grant(pg: &Pg, user: &str, password: &str, read_only: bool) -> Grant {
    Grant {
        credential: "warehouse".into(),
        placeholder: PLACEHOLDER.into(),
        upstream: Upstream {
            host: "127.0.0.1".into(),
            port: pg.port,
            database: "postgres".into(),
            user: user.into(),
            password: password.into(),
            tls: Tls {
                mode: SslMode::Disable,
                name: None,
                ca: None,
            },
        },
        guard: Guard {
            read_only,
            statement_timeout_ms: None,
        },
    }
}

fn reader(pg: &Pg) -> Grant {
    grant(pg, "reader", pg::READER_PASSWORD, true)
}

type Sessions = Arc<Mutex<Vec<Session>>>;

/// A proxy holding `grants`, served on a loopback port as dined serves
/// each connection a sandbox opens; and the sessions it records.
async fn serve(grants: Vec<Grant>) -> (Arc<Proxy>, u16, Sessions) {
    let sessions: Sessions = Arc::default();
    let s = sessions.clone();
    let proxy = Arc::new(Proxy::new(Box::new(move |x| s.lock().unwrap().push(x))));
    proxy.set(grants);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let p = proxy.clone();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            let p = p.clone();
            tokio::spawn(async move { p.serve(c).await });
        }
    });
    (proxy, port, sessions)
}

/// psql in a blocking thread, so the proxy keeps running meanwhile.
async fn ask(port: u16, password: &str, sql: &str) -> Result<String, String> {
    ask_with(port, password, sql, &[]).await
}

async fn ask_with(
    port: u16,
    password: &str,
    sql: &str,
    env: &[(&'static str, &'static str)],
) -> Result<String, String> {
    let (password, sql, env) = (password.to_owned(), sql.to_owned(), env.to_vec());
    tokio::task::spawn_blocking(move || psql(port, &password, &sql, &env))
        .await
        .unwrap()
}

async fn wait_sessions(s: &Sessions, n: usize) -> Vec<Session> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        // Other programs on a shared machine sometimes connect to a port
        // they think is theirs (an HTTP GET, say): not the tests' clients.
        let got: Vec<Session> = s
            .lock()
            .unwrap()
            .iter()
            .filter(|x| !x.end.starts_with("client sent a malformed startup"))
            .cloned()
            .collect();
        if got.len() >= n {
            return got;
        }
        assert!(
            Instant::now() < deadline,
            "only {} sessions recorded",
            got.len()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// psql logs in with the placeholder and runs as the credential's user on
// the credential's database, whatever user and database it asked for. The
// session's record names the credential and counts the bytes, and nothing
// it records holds the real password.
#[tokio::test]
async fn a_sandbox_queries_through_the_proxy_with_only_its_placeholder() {
    let pg = Pg::start(false);
    let (_p, port, sessions) = serve(vec![reader(&pg)]).await;
    let got = ask(
        port,
        PLACEHOLDER,
        "select current_user || ' ' || current_database() || ' ' || body from notes",
    )
    .await
    .unwrap();
    assert_eq!(got, "reader postgres first");
    let s = wait_sessions(&sessions, 1).await;
    assert_eq!(s[0].credential, "warehouse");
    assert!(
        s[0].bytes_from_client > 0 && s[0].bytes_to_client > 0,
        "{:?}",
        s[0]
    );
    assert!(s[0].ended_ms >= s[0].started_ms);
    assert_eq!(s[0].statements, 1);
    let shown = format!("{:?}", s[0]);
    assert!(!shown.contains(pg::READER_PASSWORD), "{shown}");
    assert!(!format!("{:?}", reader(&pg)).contains(pg::READER_PASSWORD));
}

// Only the placeholder made for this sandbox opens a session: another
// sandbox's, or the real password itself, is refused before anything
// reaches the database.
#[tokio::test]
async fn another_sandboxs_placeholder_and_the_real_password_are_refused() {
    let pg = Pg::start(false);
    let (_p, port, sessions) = serve(vec![reader(&pg)]).await;
    for wrong in [
        "dine-pg-placeholder-for-sandbox-b",
        pg::READER_PASSWORD,
        "x",
    ] {
        let e = ask(port, wrong, "select 1").await.unwrap_err();
        assert!(e.contains("password authentication failed"), "{e}");
    }
    let s = wait_sessions(&sessions, 3).await;
    assert!(
        s.iter().all(|x| x.refused == 1 && x.statements == 0),
        "{s:?}"
    );
}

#[tokio::test]
async fn a_write_is_refused_when_the_credential_is_read_only() {
    let pg = Pg::start(false);
    // Even a role that could write is held to reading.
    let (_p, port, _) = serve(vec![grant(&pg, "writer", pg::WRITER_PASSWORD, true)]).await;
    for sql in [
        "insert into notes values (2, 'x')",
        "select 1; delete from notes",
        "with gone as (delete from notes returning *) select * from gone",
        "select * into copied from notes",
        "explain analyze delete from notes",
        "select set_config('default_transaction_read_only', 'off', false)",
        "set default_transaction_read_only = off",
        "set role postgres",
        "begin read write",
        "copy notes from stdin",
    ] {
        let e = ask(port, PLACEHOLDER, sql).await.unwrap_err();
        assert!(e.contains("read-only"), "{sql}: {e}");
    }
    // Reads, with comments and quoted semicolons, still work.
    let ok = ask(
        port,
        PLACEHOLDER,
        // Last: psql before 15 prints only the last statement's result.
        "/* a; comment */ show server_version_num; explain select 1; select body from notes where body <> 'a;b'",
    )
    .await
    .unwrap();
    assert!(ok.ends_with("first"), "{ok}");
    // A startup option cannot turn the guard off.
    let shown = ask_with(
        port,
        PLACEHOLDER,
        "show default_transaction_read_only",
        &[("PGOPTIONS", "-c default_transaction_read_only=off")],
    )
    .await
    .unwrap();
    assert_eq!(shown, "on");
    assert_eq!(pg.admin("select count(*) from notes"), "1");
}

// The extended protocol (Parse, Bind, Execute) and function calls are held
// to the same guard, and a refusal answers in order: the batch before it
// keeps its results and the session goes on.
#[tokio::test]
async fn the_extended_protocol_and_function_calls_are_guarded_too() {
    let pg = Pg::start(false);
    let (_p, port, _) = serve(vec![grant(&pg, "writer", pg::WRITER_PASSWORD, true)]).await;
    let mut c = Raw::connect(port, PLACEHOLDER, &[]).await.unwrap();
    let parse = |sql: &str| msg(b'P', &[cstr(""), cstr(sql), vec![0, 0]].concat());
    let bind = msg(b'B', &[cstr(""), cstr(""), vec![0, 0, 0, 0, 0, 0]].concat());
    let exec = msg(b'E', &[cstr(""), vec![0, 0, 0, 0]].concat());
    let sync = msg(b'S', &[]);
    // A good statement, then a bad one, in one batch.
    let mut batch = [
        parse("select body from notes"),
        bind.clone(),
        exec.clone(),
        sync.clone(),
    ]
    .concat();
    batch.extend(
        [
            parse("update notes set body = 'changed'"),
            bind.clone(),
            exec.clone(),
            sync.clone(),
        ]
        .concat(),
    );
    c.send(&batch).await;
    let first = c.until_ready().await.unwrap();
    assert_eq!(first_column(&first), ["first"]);
    let second = c.until_ready().await.unwrap();
    assert!(
        errors(&second).iter().any(|e| e.contains("read-only")),
        "{second:?}"
    );
    // A function call by OID is refused.
    c.send(&msg(
        b'F',
        &[1u32.to_be_bytes().to_vec(), vec![0, 0, 0, 0, 0, 0]].concat(),
    ))
    .await;
    let f = c.until_ready().await.unwrap();
    assert!(errors(&f).iter().any(|e| e.contains("read-only")), "{f:?}");
    // And the session still answers.
    c.send(&msg(b'Q', &cstr("select 41 + 1"))).await;
    assert_eq!(first_column(&c.until_ready().await.unwrap()), ["42"]);
    assert_eq!(pg.admin("select body from notes"), "first");
}

#[tokio::test]
async fn writes_go_through_when_the_credential_allows_them() {
    let pg = Pg::start(false);
    let (_p, port, _) = serve(vec![grant(&pg, "writer", pg::WRITER_PASSWORD, false)]).await;
    ask(port, PLACEHOLDER, "insert into notes values (2, 'second')")
        .await
        .unwrap();
    assert_eq!(pg.admin("select count(*) from notes"), "2");
}

// Removing the grant refuses its placeholder from then on and ends the
// sessions it has open, even one in the middle of a statement.
#[tokio::test]
async fn revoking_the_grant_cuts_its_sessions() {
    let pg = Pg::start(false);
    let (proxy, port, sessions) = serve(vec![reader(&pg)]).await;
    let mut c = Raw::connect(port, PLACEHOLDER, &[]).await.unwrap();
    c.send(&msg(b'Q', &cstr("select pg_sleep(60)"))).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let at = Instant::now();
    proxy.set(Vec::new());
    let end = c.until_ready().await;
    assert!(end.is_err() || errors(&end.unwrap()).iter().any(|e| e.contains("revoked")));
    assert!(at.elapsed() < Duration::from_secs(5));
    let s = wait_sessions(&sessions, 1).await;
    assert!(s[0].end.contains("revoked"), "{:?}", s[0]);
    let e = ask(port, PLACEHOLDER, "select 1").await.unwrap_err();
    assert!(e.contains("password authentication failed"), "{e}");
    // The database closed its side too.
    let deadline = Instant::now() + Duration::from_secs(10);
    while pg.admin("select count(*) from pg_stat_activity where usename = 'reader'") != "0" {
        assert!(Instant::now() < deadline, "the reader's backend lives on");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// The proxy keeps its own clock: a statement past the credential's limit
// is cancelled upstream, whatever the session set, and the session goes on.
#[tokio::test]
async fn a_statement_past_the_timeout_is_cancelled() {
    let pg = Pg::start(false);
    let mut g = grant(&pg, "writer", pg::WRITER_PASSWORD, false);
    g.guard.statement_timeout_ms = Some(500);
    let (_p, port, _) = serve(vec![g]).await;
    let mut c = Raw::connect(port, PLACEHOLDER, &[]).await.unwrap();
    c.send(&msg(b'Q', &cstr("set statement_timeout = 0"))).await;
    c.until_ready().await.unwrap();
    let at = Instant::now();
    c.send(&msg(b'Q', &cstr("select pg_sleep(30)"))).await;
    let got = c.until_ready().await.unwrap();
    assert!(!errors(&got).is_empty(), "{got:?}");
    assert!(at.elapsed() < Duration::from_secs(5), "{:?}", at.elapsed());
    c.send(&msg(b'Q', &cstr("select 1"))).await;
    assert_eq!(first_column(&c.until_ready().await.unwrap()), ["1"]);
}

// A client's cancel request names the key the proxy gave it, and reaches
// the backend through the proxy; a made-up key cancels nothing.
#[tokio::test]
async fn a_cancel_request_reaches_its_own_session_only() {
    let pg = Pg::start(false);
    let (_p, port, _) = serve(vec![reader(&pg)]).await;
    let mut c = Raw::connect(port, PLACEHOLDER, &[]).await.unwrap();
    let cancel = |pid: u32, key: &[u8]| {
        let mut m = 16u32.to_be_bytes().to_vec();
        m.extend(80877102u32.to_be_bytes());
        m.extend(pid.to_be_bytes());
        m.extend(key);
        m
    };
    c.send(&msg(b'Q', &cstr("select pg_sleep(3)"))).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut other = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut other, &cancel(c.key.0 ^ 1, &c.key.1))
        .await
        .unwrap();
    let ran = c.until_ready().await.unwrap();
    assert!(errors(&ran).is_empty(), "a made-up key cancelled: {ran:?}");

    c.send(&msg(b'Q', &cstr("select pg_sleep(30)"))).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let at = Instant::now();
    let mut other = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    tokio::io::AsyncWriteExt::write_all(&mut other, &cancel(c.key.0, &c.key.1))
        .await
        .unwrap();
    let got = c.until_ready().await.unwrap();
    assert!(errors(&got).iter().any(|e| e.contains("cancel")), "{got:?}");
    assert!(at.elapsed() < Duration::from_secs(5));
}

// SCRAM-SHA-256 and md5 logins upstream both work; a wrong real password
// tells the client dine could not log in, never what the password was.
#[tokio::test]
async fn the_proxy_logs_in_with_scram_or_md5() {
    let pg = Pg::start(false);
    let md5 = grant(&pg, "old", pg::OLD_PASSWORD, true);
    let (_p, port, _) = serve(vec![md5]).await;
    assert_eq!(
        ask(port, PLACEHOLDER, "select current_user").await.unwrap(),
        "old"
    );
    let bad = grant(&pg, "reader", "not-the-password", true);
    let (_p, port, _) = serve(vec![bad]).await;
    let e = ask(port, PLACEHOLDER, "select 1").await.unwrap_err();
    assert!(e.contains("dine could not log in to the database"), "{e}");
    assert!(!e.contains("not-the-password"), "{e}");
}

// verify-full checks the server's certificate against the credential's CA
// and the name it is for, which may differ from the address dialled (a
// relay on a WireGuard address in front of a managed database). A wrong
// name, an unknown CA or a server without TLS is refused, never retried
// in plain text.
#[tokio::test]
async fn tls_upstream_is_verified_against_the_name_given() {
    let pg = Pg::start(true);
    let with = |mode: SslMode, name: Option<&str>, ca: Option<String>| {
        let mut g = reader(&pg);
        g.upstream.tls = Tls {
            mode,
            name: name.map(str::to_owned),
            ca,
        };
        g
    };
    let ca = pg.ca_pem.clone();
    let (_p, port, _) = serve(vec![with(
        SslMode::VerifyFull,
        Some(pg::TLS_NAME),
        ca.clone(),
    )])
    .await;
    assert_eq!(
        ask(
            port,
            PLACEHOLDER,
            "select ssl from pg_stat_ssl where pid = pg_backend_pid()"
        )
        .await
        .unwrap(),
        "t"
    );
    for bad in [
        with(SslMode::VerifyFull, Some("other.example.com"), ca.clone()),
        with(SslMode::VerifyFull, Some(pg::TLS_NAME), None),
    ] {
        let (_p, port, _) = serve(vec![bad]).await;
        let e = ask(port, PLACEHOLDER, "select 1").await.unwrap_err();
        assert!(
            e.contains("dine could not log in to the database") && e.contains("certificate"),
            "{e}"
        );
    }
    // require encrypts without checking the name.
    let (_p, port, _) = serve(vec![with(SslMode::Require, None, None)]).await;
    assert_eq!(
        ask(
            port,
            PLACEHOLDER,
            "select ssl from pg_stat_ssl where pid = pg_backend_pid()"
        )
        .await
        .unwrap(),
        "t"
    );

    let plain = Pg::start(false);
    let mut g = reader(&plain);
    g.upstream.tls.mode = SslMode::Require;
    let (_p, port, _) = serve(vec![g]).await;
    let e = ask(port, PLACEHOLDER, "select 1").await.unwrap_err();
    assert!(e.contains("TLS"), "{e}");
}

// While a sandbox's databases cannot be served (a restarted worker without
// its credentials), a client is answered, after its startup, with a FATAL
// error carrying the reason: psql prints it.
#[tokio::test]
async fn a_client_is_told_why_its_databases_cannot_be_served() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        dine::pg_proxy::unavailable(server, "dine: not loaded yet; try again in a moment").await
    });
    // psql asks for TLS first, then sends its startup.
    client
        .write_all(&[0, 0, 0, 8, 4, 210, 22, 47])
        .await
        .unwrap();
    let mut n = [0u8; 1];
    client.read_exact(&mut n).await.unwrap();
    assert_eq!(&n, b"N");
    let mut body = 196608u32.to_be_bytes().to_vec();
    body.extend(cstr("user"));
    body.extend(cstr("agent"));
    body.push(0);
    let mut startup = ((body.len() + 4) as u32).to_be_bytes().to_vec();
    startup.extend(body);
    client.write_all(&startup).await.unwrap();
    let mut back = Vec::new();
    client.read_to_end(&mut back).await.unwrap();
    assert_eq!(back[0], b'E');
    let len = u32::from_be_bytes(back[1..5].try_into().unwrap()) as usize;
    let fields = &back[5..1 + len];
    let text = String::from_utf8_lossy(fields);
    assert!(text.contains("FATAL") && text.contains("57P03"), "{text}");
    assert!(
        text.contains("not loaded yet; try again in a moment"),
        "{text}"
    );
}
