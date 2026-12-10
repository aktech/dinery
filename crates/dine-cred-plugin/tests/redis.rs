//! The Redis plug-in's session logic, run in this process against a real
//! redis-server: the client is one end of a Unix socket pair and the dial
//! connects directly.

mod common;

use common::*;
use dine_cred_plugin::Start;
use dine_cred_plugin::redis::{Config, session};
use std::collections::BTreeMap;
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::thread::JoinHandle;

/// A credential for the test server: `user` and `db` if given.
fn credential(redis: &Redis, user: Option<&str>, db: Option<&str>, password: &str) -> Config {
    let mut fields = BTreeMap::from([
        ("host".to_string(), "127.0.0.1".to_string()),
        ("port".to_string(), redis.port.to_string()),
    ]);
    if let Some(user) = user {
        fields.insert("user".into(), user.into());
    }
    if let Some(db) = db {
        fields.insert("db".into(), db.into());
    }
    let start = Start {
        credential: "cache".into(),
        sandbox: "dine-test".into(),
        placeholder: PLACEHOLDER.into(),
        fields,
        secrets: BTreeMap::from([("password".to_string(), password.to_string())]),
    };
    Config::from_start(&start).unwrap()
}

/// A client connected to a session of the plug-in; the handle gives the
/// reason the session ended with.
fn connect(config: Config) -> (Resp<UnixStream>, JoinHandle<String>) {
    let (client, theirs) = UnixStream::pair().unwrap();
    let ended = std::thread::spawn(move || {
        session(&theirs, &config, PLACEHOLDER, |host, port| {
            TcpStream::connect((host, port))
        })
    });
    (Resp::new(client), ended)
}

fn agent(redis: &Redis) -> (Resp<UnixStream>, JoinHandle<String>) {
    connect(credential(redis, Some(AGENT_USER), None, AGENT_PASS))
}

fn ok() -> Reply {
    Reply::Simple("OK".into())
}

/// Nothing the client received holds a password.
fn assert_no_secret(client: &Resp<UnixStream>) {
    for secret in [AGENT_PASS, ADMIN_PASS] {
        assert!(
            !contains(client.received(), secret),
            "the client saw a password"
        );
    }
}

#[test]
fn the_placeholder_opens_a_session_as_the_credentials_user() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", "agent", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["ACL", "WHOAMI"]), Reply::bulk(AGENT_USER));
    assert_eq!(c.cmd(&["SET", "k", "v"]), ok());
    assert_eq!(c.cmd(&["GET", "k"]), Reply::bulk("v"));
    drop(c);
    assert_eq!(ended.join().unwrap(), "client closed");
}

#[test]
fn without_a_user_the_session_is_the_default_users() {
    let redis = Redis::start();
    let (mut c, _) = connect(credential(&redis, None, None, ADMIN_PASS));
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["ACL", "WHOAMI"]), Reply::bulk("default"));
    assert_no_secret(&c);
}

#[test]
fn before_login_only_auth_hello_ping_and_quit_are_answered() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["PING"]), Reply::Simple("PONG".into()));
    assert!(c.cmd(&["GET", "k"]).err().starts_with("NOAUTH"));
    assert!(
        c.cmd(&["CONFIG", "GET", "requirepass"])
            .err()
            .starts_with("NOAUTH")
    );
    assert!(c.cmd(&["HELLO", "3"]).err().starts_with("NOAUTH"));
    assert_eq!(c.cmd(&["QUIT"]), ok());
    assert!(c.closed());
    assert_no_secret(&c);
}

#[test]
fn a_wrong_placeholder_is_refused_and_ends_the_session() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    let refused = c.cmd(&["AUTH", AGENT_USER, AGENT_PASS]);
    assert!(refused.err().starts_with("WRONGPASS"), "{refused:?}");
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "wrong placeholder");
    assert_no_secret(&c);
}

#[test]
fn a_login_the_server_refuses_gives_a_generic_error() {
    let redis = Redis::start();
    let (mut c, ended) = connect(credential(
        &redis,
        Some(AGENT_USER),
        None,
        "not-the-password",
    ));
    let refused = c.cmd(&["AUTH", PLACEHOLDER]);
    assert_eq!(
        refused.err(),
        "ERR dine: the server refused the plug-in's login"
    );
    assert!(c.closed());
    assert!(ended.join().unwrap().contains("refused"));
    assert!(!contains(c.received(), "not-the-password"));
}

#[test]
fn config_is_refused_and_ends_the_session() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    let refused = c.cmd(&["config", "GET", "requirepass"]);
    assert_eq!(
        refused.err(),
        "ERR dine: CONFIG is not allowed through dine's redis plug-in"
    );
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "refused CONFIG");
    assert_no_secret(&c);
}

#[test]
fn a_second_login_is_refused() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert!(
        c.cmd(&["AUTH", "default", ADMIN_PASS])
            .err()
            .contains("AUTH is not allowed")
    );
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "refused AUTH");
}

#[test]
fn commands_that_reach_past_the_credential_are_refused() {
    let redis = Redis::start();
    let refused: &[&[&str]] = &[
        &["RESET"],
        &["HELLO", "3", "AUTH", "default", ADMIN_PASS],
        &["HELLO", "3", "SETNAME", "x"],
        &["SELECT", "1"],
        &["ACL", "LIST"],
        &["acl", "setuser", "x"],
        &["MIGRATE", "127.0.0.1", "1", "k", "0", "1"],
        &["REPLICAOF", "NO", "ONE"],
        &["SLAVEOF", "NO", "ONE"],
        &["SYNC"],
        &["PSYNC", "?", "-1"],
        &["MONITOR"],
        &["MODULE", "LIST"],
        &["DEBUG", "SLEEP", "0"],
        &["FAILOVER"],
    ];
    for cmd in refused {
        let (mut c, ended) = agent(&redis);
        assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
        let name = cmd[0].to_ascii_uppercase();
        assert_eq!(
            c.cmd(cmd).err(),
            format!("ERR dine: {name} is not allowed through dine's redis plug-in"),
            "{cmd:?}"
        );
        assert!(c.closed(), "{cmd:?}");
        assert_eq!(ended.join().unwrap(), format!("refused {name}"));
    }
}

#[test]
fn the_credentials_database_is_selected_and_only_it() {
    let redis = Redis::start();
    let (mut c, _) = connect(credential(&redis, Some(AGENT_USER), Some("2"), AGENT_PASS));
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["SET", "in-db", "two"]), ok());
    assert_eq!(c.cmd(&["SELECT", "2"]), ok());
    // A plain HELLO, without AUTH or SETNAME, passes.
    assert!(matches!(c.cmd(&["HELLO", "2"]), Reply::Array(_)));
    let mut admin = redis.admin();
    assert_eq!(admin.cmd(&["SELECT", "2"]), ok());
    assert_eq!(admin.cmd(&["GET", "in-db"]), Reply::bulk("two"));
    assert!(
        c.cmd(&["SELECT", "0"])
            .err()
            .contains("SELECT is not allowed")
    );
}

#[test]
fn hello_with_auth_logs_in_and_names_the_connection() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    let hello = c.cmd(&[
        "HELLO",
        "3",
        "AUTH",
        "agent",
        PLACEHOLDER,
        "SETNAME",
        "worker",
    ]);
    let Reply::Map(fields) = hello else {
        panic!("a RESP3 map: {hello:?}");
    };
    assert!(fields.contains(&(Reply::bulk("proto"), Reply::Int(3))));
    assert_eq!(c.cmd(&["CLIENT", "GETNAME"]), Reply::bulk("worker"));
    assert_eq!(c.cmd(&["ACL", "WHOAMI"]), Reply::bulk(AGENT_USER));
    assert_no_secret(&c);
}

#[test]
fn hello_with_a_wrong_placeholder_is_refused() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    let refused = c.cmd(&["HELLO", "3", "AUTH", "agent", "nope"]);
    assert!(refused.err().starts_with("WRONGPASS"));
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "wrong placeholder");
}

#[test]
fn a_pipelined_batch_gets_every_reply_in_order() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    let mut batch = Vec::new();
    for i in 0..500 {
        let (k, v) = (format!("k{i}"), format!("v{i}"));
        batch.extend(encode(&[b"SET", k.as_bytes(), v.as_bytes()]));
        batch.extend(encode(&[b"GET", k.as_bytes()]));
    }
    c.send_raw(&batch);
    for i in 0..500 {
        assert_eq!(c.reply(), ok());
        assert_eq!(c.reply(), Reply::bulk(&format!("v{i}")));
    }
}

#[test]
fn big_values_stream_through() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    let big: Vec<u8> = (0..(4 << 20)).map(|i| (i % 251) as u8).collect();
    assert_eq!(c.cmd_bytes(&[b"SET", b"big", &big]), ok());
    assert_eq!(c.cmd(&["GET", "big"]), Reply::Bulk(Some(big.clone())));
    // A long first or second element is no command the plug-in refuses.
    let long = vec![b'x'; 2048];
    assert_eq!(
        c.cmd_bytes(&[b"ECHO", &long]),
        Reply::Bulk(Some(long.clone()))
    );
    assert!(matches!(c.cmd_bytes(&[&long]), Reply::Error(_)));
    assert_eq!(c.cmd(&["PING"]), Reply::Simple("PONG".into()));
}

#[test]
fn inline_commands_are_refused() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    c.send_raw(b"AUTH dine-plugin-5d1e0c7b\r\n");
    assert!(c.reply().err().contains("dine:"));
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "inline command");
}

#[test]
fn the_server_closing_ends_the_session() {
    let redis = Redis::start();
    let (mut c, ended) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["QUIT"]), ok());
    assert!(c.closed());
    assert_eq!(ended.join().unwrap(), "server closed");
}

/// Logs in through the plug-in, sends `cmd` and checks the plug-in refused
/// it by `name` and ended the session.
fn assert_refused(redis: &Redis, cmd: &[&str], name: &str) {
    let (mut c, ended) = agent(redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(
        c.cmd(cmd).err(),
        format!("ERR dine: {name} is not allowed through dine's redis plug-in"),
        "{cmd:?}"
    );
    assert!(c.closed(), "{cmd:?}");
    assert_eq!(ended.join().unwrap(), format!("refused {name}"), "{cmd:?}");
}

#[test]
fn a_script_cannot_reach_another_database() {
    let redis = Redis::start();
    let mut admin = redis.admin();
    assert_eq!(admin.cmd(&["SELECT", "5"]), ok());
    assert_eq!(admin.cmd(&["SET", "elsewhere", "secret-value"]), ok());
    let script = "redis.call('SELECT', 5); return redis.call('GET', 'elsewhere')";
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    let reply = c.cmd(&["EVAL", script, "0"]);
    assert!(!contains(c.received(), "secret-value"), "{reply:?}");
    assert_refused(&redis, &["EVAL", script, "0"], "EVAL");
}

#[test]
fn move_does_not_reach_another_database() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["SET", "moved", "v"]), ok());
    let _ = c.cmd(&["MOVE", "moved", "5"]);
    let mut admin = redis.admin();
    assert_eq!(admin.cmd(&["SELECT", "5"]), ok());
    assert_eq!(admin.cmd(&["EXISTS", "moved"]), Reply::Int(0));
}

#[test]
fn scripts_functions_and_whole_server_commands_are_refused() {
    let redis = Redis::start();
    let sha = "e0e1f9fabfc9d4800c877a703b823ac0578ff8db";
    let refused: &[&[&str]] = &[
        &["EVALSHA", sha, "0"],
        &["eval_ro", "return 1", "0"],
        &["EVALSHA_RO", sha, "0"],
        &["FCALL", "f", "0"],
        &["FCALL_RO", "f", "0"],
        &["FUNCTION", "LIST"],
        &["SCRIPT", "FLUSH"],
        &["SWAPDB", "0", "5"],
        &["MOVE", "k", "5"],
        &["SHUTDOWN", "NOSAVE"],
    ];
    for cmd in refused {
        assert_refused(&redis, cmd, &cmd[0].to_ascii_uppercase());
    }
}

#[test]
fn client_reaches_only_the_sessions_own_connection() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    let passes: &[&[&str]] = &[
        &["CLIENT", "SETNAME", "worker"],
        &["client", "getname"],
        &["CLIENT", "ID"],
        &["CLIENT", "INFO"],
        &["CLIENT", "SETINFO", "LIB-NAME", "x"],
        &["CLIENT", "NO-EVICT", "OFF"],
        &["CLIENT", "NO-TOUCH", "OFF"],
        &["CLIENT", "REPLY", "ON"],
    ];
    for cmd in passes {
        let reply = c.cmd(cmd);
        assert!(
            !matches!(&reply, Reply::Error(e) if e.contains("dine:")),
            "{cmd:?}: {reply:?}"
        );
    }
    assert_eq!(c.cmd(&["CLIENT", "GETNAME"]), Reply::bulk("worker"));
    let refused: &[&[&str]] = &[
        &["CLIENT"],
        &["CLIENT", "LIST"],
        &["client", "kill", "ID", "1"],
        &["CLIENT", "PAUSE", "1"],
        &["CLIENT", "TRACKING", "ON", "REDIRECT", "1"],
        &["CLIENT", "UNBLOCK", "1"],
    ];
    for cmd in refused {
        assert_refused(&redis, cmd, "CLIENT");
    }
}

#[test]
fn copy_stays_in_the_credentials_database() {
    let redis = Redis::start();
    let (mut c, _) = agent(&redis);
    assert_eq!(c.cmd(&["AUTH", PLACEHOLDER]), ok());
    assert_eq!(c.cmd(&["SET", "src", "v"]), ok());
    assert_eq!(c.cmd(&["COPY", "src", "dst"]), Reply::Int(1));
    assert_eq!(c.cmd(&["GET", "dst"]), Reply::bulk("v"));
    // Keys named DB are only keys.
    assert_eq!(c.cmd(&["COPY", "src", "DB"]), Reply::Int(1));
    assert_eq!(c.cmd(&["COPY", "DB", "db2", "REPLACE"]), Reply::Int(1));
    let _ = c.cmd(&["COPY", "src", "copied", "DB", "5"]);
    let mut admin = redis.admin();
    assert_eq!(admin.cmd(&["SELECT", "5"]), ok());
    assert_eq!(admin.cmd(&["EXISTS", "copied"]), Reply::Int(0));
    let long = "k".repeat(2048);
    let refused: &[&[&str]] = &[
        &["COPY", "src", "copied", "DB", "5"],
        &["copy", "src", "copied", "replace", "db", "5"],
        // A DB the plug-in would not read in full.
        &["COPY", "src", "copied", "REPLACE", "REPLACE", "DB", "5"],
        &["COPY", "src", "copied", "DB", &long],
        &["COPY", &long, "copied"],
    ];
    for cmd in refused {
        assert_refused(&redis, cmd, "COPY");
    }
}
