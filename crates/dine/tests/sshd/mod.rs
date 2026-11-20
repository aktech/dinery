//! A real OpenSSH server for tests, run as the test's own user on a
//! loopback port with a host key of its own. `DINE_TEST_SSHD` names the
//! sshd binary, else /usr/sbin/sshd.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub struct Sshd {
    pub port: u16,
    pub dir: PathBuf,
    /// `ssh-ed25519 AAAA...`
    pub host_key: String,
    child: Child,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn sshd_bin() -> PathBuf {
    let bin = std::env::var_os("DINE_TEST_SSHD")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/usr/sbin/sshd".into());
    assert!(
        bin.exists(),
        "these tests need OpenSSH's sshd: install openssh-server or set DINE_TEST_SSHD to an sshd binary"
    );
    bin
}

pub fn me() -> String {
    String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned()
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

impl Sshd {
    /// Starts sshd letting in `authorized` (one public key line).
    pub fn start(dir: &Path, authorized: &str) -> Sshd {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let hk = dir.join("host_ed25519");
        assert!(
            Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(&hk)
                .status()
                .unwrap()
                .success()
        );
        let host_key = std::fs::read_to_string(hk.with_extension("pub")).unwrap();
        let host_key = host_key
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        std::fs::write(dir.join("authorized_keys"), format!("{authorized}\n")).unwrap();
        let port = free_port();
        let cfg = dir.join("sshd_config");
        std::fs::write(
            &cfg,
            format!(
                "Port {port}\nListenAddress 127.0.0.1\nHostKey {hk}\nPidFile {pid}\nAuthorizedKeysFile {ak}\n\
                 StrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n\
                 PubkeyAuthentication yes\nLogLevel VERBOSE\n",
                hk = hk.display(),
                pid = dir.join("sshd.pid").display(),
                ak = dir.join("authorized_keys").display(),
            ),
        )
        .unwrap();
        let child = Command::new(sshd_bin())
            .args(["-D", "-e", "-f"])
            .arg(&cfg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("sshd.log")).unwrap())
            .spawn()
            .unwrap();
        let s = Sshd {
            port,
            dir: dir.to_owned(),
            host_key,
            child,
        };
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(
                std::time::Instant::now() < until,
                "sshd did not start: {}",
                s.log()
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        s
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("sshd.log")).unwrap_or_default()
    }

    pub fn known_hosts_line(&self) -> String {
        format!("[127.0.0.1]:{} {}", self.port, self.host_key)
    }
}

/// Runs `ssh` to `user@127.0.0.1:port` with only the agent at `sock` and
/// only the host keys in `known_hosts`, strictly checked. Returns whether
/// it logged in and ran `echo`, and what it printed.
pub fn ssh(sock: &Path, known_hosts: &Path, user: &str, port: u16) -> (bool, String) {
    let out = Command::new("ssh")
        .args([
            "-F",
            "/dev/null",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
        ])
        .arg("-o")
        .arg(format!("IdentityAgent={}", sock.display()))
        .arg("-o")
        .arg(format!("UserKnownHostsFile={}", known_hosts.display()))
        .args([
            "-o",
            "GlobalKnownHostsFile=/dev/null",
            "-o",
            "ConnectTimeout=10",
        ])
        .args([
            "-p",
            &port.to_string(),
            "-l",
            user,
            "127.0.0.1",
            "echo",
            "logged-in",
        ])
        .env_remove("SSH_AUTH_SOCK")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success() && text.contains("logged-in"), text)
}
