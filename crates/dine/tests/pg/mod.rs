//! A real PostgreSQL for the database proxy tests, run as the test's own
//! user on a loopback port, with its own data directory. `DINE_TEST_PG_BIN`
//! names the directory holding initdb, postgres and psql, else the newest
//! /usr/lib/postgresql/*/bin. It has three roles:
//! `reader` (SCRAM, may only read), `writer` (SCRAM, owns the table) and
//! `old` (an md5 password), and a table `notes` with one row.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const READER_PASSWORD: &str = "reader-real-password-7f3a9c";
pub const WRITER_PASSWORD: &str = "writer-real-password-2b8e41";
pub const OLD_PASSWORD: &str = "old-real-password-c09d5e";
/// The name the server's certificate is for, which is not where it listens.
pub const TLS_NAME: &str = "db.example.com";

pub fn bin_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("DINE_TEST_PG_BIN") {
        return d.into();
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir("/usr/lib/postgresql")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("bin"))
        .filter(|b| b.join("postgres").exists())
        .collect();
    found.sort_by_key(|p| {
        p.parent()
            .and_then(|v| v.file_name())
            .and_then(|v| v.to_str())
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0)
    });
    found.pop().expect(
        "these tests need PostgreSQL: install postgresql or set DINE_TEST_PG_BIN to the directory holding initdb, postgres and psql",
    )
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub struct Pg {
    pub port: u16,
    pub dir: PathBuf,
    /// The CA that signed the server's certificate, when it has TLS.
    pub ca_pem: Option<String>,
    child: Child,
}

impl Drop for Pg {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn run(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn openssl(dir: &Path, args: &[&str]) {
    run(Command::new("openssl").args(args).current_dir(dir));
}

impl Pg {
    pub fn start(tls: bool) -> Pg {
        let dir = std::env::temp_dir().join(format!(
            "dine-pg-{}-{}",
            std::process::id(),
            crate::common::unique()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = dir.join("data");
        let bin = bin_dir();
        run(Command::new(bin.join("initdb"))
            .args(["-U", "postgres", "--auth=trust", "-E", "UTF8", "-D"])
            .arg(&data));
        // Everyone but the superuser logs in with a password; the stored
        // kind (SCRAM or md5) picks the exchange.
        std::fs::write(
            data.join("pg_hba.conf"),
            "local all postgres trust\nhost all postgres 127.0.0.1/32 trust\nhost all all 127.0.0.1/32 md5\n",
        )
        .unwrap();
        let mut ca_pem = None;
        let mut conf = String::from("listen_addresses = '127.0.0.1'\n");
        if tls {
            openssl(
                &dir,
                &[
                    "req",
                    "-x509",
                    "-newkey",
                    "ec",
                    "-pkeyopt",
                    "ec_paramgen_curve:P-256",
                    "-nodes",
                    "-keyout",
                    "ca.key",
                    "-out",
                    "ca.pem",
                    "-days",
                    "2",
                    "-subj",
                    "/CN=dine test CA",
                ],
            );
            std::fs::write(
                dir.join("ext.cnf"),
                format!("subjectAltName=DNS:{TLS_NAME}\n"),
            )
            .unwrap();
            openssl(
                &dir,
                &[
                    "req",
                    "-newkey",
                    "ec",
                    "-pkeyopt",
                    "ec_paramgen_curve:P-256",
                    "-nodes",
                    "-keyout",
                    "server.key",
                    "-out",
                    "server.csr",
                    "-subj",
                    &format!("/CN={TLS_NAME}"),
                ],
            );
            openssl(
                &dir,
                &[
                    "x509",
                    "-req",
                    "-in",
                    "server.csr",
                    "-CA",
                    "ca.pem",
                    "-CAkey",
                    "ca.key",
                    "-CAcreateserial",
                    "-out",
                    "server.pem",
                    "-days",
                    "2",
                    "-extfile",
                    "ext.cnf",
                ],
            );
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                dir.join("server.key"),
                std::fs::Permissions::from_mode(0o600),
            )
            .unwrap();
            conf.push_str(&format!(
                "ssl = on\nssl_cert_file = '{}'\nssl_key_file = '{}'\n",
                dir.join("server.pem").display(),
                dir.join("server.key").display()
            ));
            ca_pem = Some(std::fs::read_to_string(dir.join("ca.pem")).unwrap());
        }
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(data.join("postgresql.conf"))
            .unwrap();
        std::io::Write::write_all(&mut f, conf.as_bytes()).unwrap();
        let port = free_port();
        let child = Command::new(bin.join("postgres"))
            .arg("-D")
            .arg(&data)
            .args(["-p", &port.to_string(), "-k"])
            .arg(&dir)
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("log")).unwrap())
            .spawn()
            .unwrap();
        let pg = Pg {
            port,
            dir,
            ca_pem,
            child,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while pg.admin_try("select 1").is_err() {
            assert!(
                Instant::now() < deadline,
                "postgres did not start: {}",
                pg.log()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        pg.admin(&format!(
            // PostgreSQL before 15 lets every role create in schema public.
            "revoke create on schema public from public;
             create role reader login password '{READER_PASSWORD}';
             create role writer login password '{WRITER_PASSWORD}';
             set password_encryption = 'md5';
             create role old login password '{OLD_PASSWORD}';
             create table notes (id int primary key, body text);
             insert into notes values (1, 'first');
             alter table notes owner to writer;
             grant select on notes to reader, old;"
        ));
        pg
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("log")).unwrap_or_default()
    }

    fn admin_try(&self, sql: &str) -> Result<String, String> {
        let out = Command::new(bin_dir().join("psql"))
            .args([
                "-X",
                "-q",
                "-tA",
                "-v",
                "ON_ERROR_STOP=1",
                "-U",
                "postgres",
                "-h",
                "127.0.0.1",
                "-p",
                &self.port.to_string(),
                "-d",
                "postgres",
                "-c",
                sql,
            ])
            .output()
            .unwrap();
        match out.status.success() {
            true => Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned()),
            false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
        }
    }

    /// Runs `sql` as the superuser, straight to the server.
    pub fn admin(&self, sql: &str) -> String {
        self.admin_try(sql).unwrap_or_else(|e| panic!("{sql}: {e}"))
    }
}

/// psql's answer to `sql` through a proxy on `port`, logging in with
/// `password`, with `env` added (PGOPTIONS, say). `Err` holds its stderr.
pub fn psql(port: u16, password: &str, sql: &str, env: &[(&str, &str)]) -> Result<String, String> {
    let out = Command::new(bin_dir().join("psql"))
        .args(["-X", "-q", "-tA", "-v", "ON_ERROR_STOP=1", "-c", sql])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env(
            "LD_LIBRARY_PATH",
            std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default(),
        )
        .env("PGHOST", "127.0.0.1")
        .env("PGPORT", port.to_string())
        .env("PGUSER", "agent")
        .env("PGDATABASE", "anything")
        .env("PGPASSWORD", password)
        .env("PGSSLMODE", "disable")
        .env("PGCONNECT_TIMEOUT", "10")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned()),
        false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
    }
}

/// A bare protocol 3.0 client, for what psql cannot send on its own:
/// extended-protocol batches, function calls and cancel requests.
pub struct Raw {
    pub s: TcpStream,
    /// The cancel key the proxy gave: (process id, secret).
    pub key: (u32, Vec<u8>),
}

pub fn msg(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut m = vec![kind];
    m.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
    m.extend_from_slice(body);
    m
}

pub fn cstr(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

impl Raw {
    /// Logs in through the proxy on `port`, with startup parameters `params`.
    pub async fn connect(
        port: u16,
        password: &str,
        params: &[(&str, &str)],
    ) -> Result<Raw, String> {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut body = 196608u32.to_be_bytes().to_vec();
        for (k, v) in [("user", "agent"), ("database", "anything")]
            .iter()
            .chain(params)
        {
            body.extend(cstr(k));
            body.extend(cstr(v));
        }
        body.push(0);
        let mut m = ((body.len() + 4) as u32).to_be_bytes().to_vec();
        m.extend(body);
        s.write_all(&m).await.unwrap();
        let mut raw = Raw {
            s,
            key: (0, Vec::new()),
        };
        loop {
            let (k, b) = raw.read().await?;
            match k {
                b'R' if b[..4] == [0, 0, 0, 3] => {
                    raw.s.write_all(&msg(b'p', &cstr(password))).await.unwrap();
                }
                b'R' => {}
                b'K' => {
                    raw.key = (
                        u32::from_be_bytes(b[..4].try_into().unwrap()),
                        b[4..].to_vec(),
                    )
                }
                b'Z' => return Ok(raw),
                b'E' => return Err(error_text(&b)),
                _ => {}
            }
        }
    }

    pub async fn read(&mut self) -> Result<(u8, Vec<u8>), String> {
        let mut head = [0u8; 5];
        tokio::time::timeout(Duration::from_secs(20), self.s.read_exact(&mut head))
            .await
            .map_err(|_| "no answer within 20 s".to_string())?
            .map_err(|e| format!("closed: {e}"))?;
        let len = u32::from_be_bytes(head[1..].try_into().unwrap()) as usize - 4;
        let mut b = vec![0u8; len];
        self.s
            .read_exact(&mut b)
            .await
            .map_err(|e| format!("closed: {e}"))?;
        Ok((head[0], b))
    }

    pub async fn send(&mut self, bytes: &[u8]) {
        self.s.write_all(bytes).await.unwrap();
    }

    /// Every message up to and including the next ReadyForQuery.
    pub async fn until_ready(&mut self) -> Result<Vec<(u8, Vec<u8>)>, String> {
        let mut got = Vec::new();
        loop {
            let m = self.read().await?;
            let done = m.0 == b'Z';
            got.push(m);
            if done {
                return Ok(got);
            }
        }
    }
}

/// The message field of an ErrorResponse body.
pub fn error_text(b: &[u8]) -> String {
    b.split(|c| *c == 0)
        .find(|f| f.first() == Some(&b'M'))
        .map(|f| String::from_utf8_lossy(&f[1..]).into_owned())
        .unwrap_or_default()
}

/// Every DataRow's first column, as text.
pub fn first_column(msgs: &[(u8, Vec<u8>)]) -> Vec<String> {
    msgs.iter()
        .filter(|(k, _)| *k == b'D')
        .map(|(_, b)| {
            let len = i32::from_be_bytes(b[2..6].try_into().unwrap());
            if len < 0 {
                String::new()
            } else {
                String::from_utf8_lossy(&b[6..6 + len as usize]).into_owned()
            }
        })
        .collect()
}

/// Every ErrorResponse's message.
pub fn errors(msgs: &[(u8, Vec<u8>)]) -> Vec<String> {
    msgs.iter()
        .filter(|(k, _)| *k == b'E')
        .map(|(_, b)| error_text(b))
        .collect()
}
