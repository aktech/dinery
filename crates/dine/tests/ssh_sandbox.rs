//! A sandbox granted an SSH key logs in to a real sshd with `ssh` (the
//! real dine-guest, under that name), through a real dined. The sandbox
//! never holds the key: dined makes the login. A host outside the key's
//! hosts is refused, and taking the key away ends a login at once.

use crate::common;
use crate::sshd;
use common::fake::World;
use common::guest_bin;
use sshd::{Sshd, me};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `ssh ARGS` inside the sandbox whose files are at `fs`.
fn sandbox_ssh(guest: &Path, fs: &Path, args: &[&str]) -> std::process::Child {
    let dir = fs.join("../bin");
    std::fs::create_dir_all(&dir).unwrap();
    let link = dir.join("ssh");
    if !link.exists() {
        std::os::unix::fs::symlink(guest, &link).unwrap();
    }
    Command::new(&link)
        .args(args)
        .env("DINE_RUN", fs.join("run/dine"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn finish(c: std::process::Child) -> (i32, String, String) {
    let o = c.wait_with_output().unwrap();
    (
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

fn anywhere(dir: &Path, needle: &[u8]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_symlink() {
            continue;
        }
        if p.is_dir() {
            out.extend(anywhere(&p, needle));
        } else if std::fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle)) {
            out.push(p);
        }
    }
    out
}

#[tokio::test]
async fn a_sandbox_logs_in_with_a_key_it_never_holds_and_loses_it_live() {
    let guest = guest_bin();
    let w = World::start_with(vec![(
        "DINE_TEST_GUEST".into(),
        guest.display().to_string(),
    )]);
    let out = w.d.cli(&["ssh-key", "gen", "lab"]);
    let public = String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|l| l.starts_with("ssh-ed25519 "))
        .unwrap()
        .to_owned();
    let s = Sshd::start(&w.d.home.join("sshd"), &public);
    w.d.cli(&[
        "ssh-key",
        "hosts",
        "lab",
        &format!("{}@127.0.0.1:{}", me(), s.port),
    ]);

    let id =
        w.d.new_agent(&["--agent", "claude", "--cred", "lab", "hello"]);
    w.wait_running(&id).await;
    let fs = w.guest(&id);
    let sock = fs.join("run/dine/ssh.sock");
    let until = Instant::now() + Duration::from_secs(20);
    while !sock.exists() {
        assert!(Instant::now() < until, "no ssh relay\n{}", w.d.log());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Its agents are told which key reaches where, and how to use it.
    let skill =
        std::fs::read_to_string(fs.join("home/dine/.claude/skills/dine-connectors/SKILL.md"))
            .unwrap();
    assert!(
        skill.contains("lab") && skill.contains(&format!("127.0.0.1:{}", s.port)),
        "{skill}"
    );
    assert!(skill.contains("ssh user@host"), "{skill}");

    let port = s.port.to_string();
    let dest = format!("{}@127.0.0.1", me());
    // The first login pins the host key from this machine, then logs in.
    let (code, out, err) = finish(sandbox_ssh(
        &guest,
        &fs,
        &["-p", &port, &dest, "echo", "from-the-host"],
    ));
    assert_eq!(
        (code, out.as_str()),
        (0, "from-the-host\n"),
        "{err}\n{}\n{}",
        w.d.log(),
        s.log()
    );
    let ls = String::from_utf8_lossy(&w.d.cli(&["ssh-key", "ls"]).stdout).into_owned();
    assert!(
        ls.contains(&format!("pinned: [127.0.0.1]:{} {}", s.port, s.host_key)),
        "{ls}"
    );

    // git over SSH goes the same way: git runs the sandbox's ssh.
    let repo = w.d.home.join("remote.git");
    assert!(
        Command::new("git")
            .args(["init", "-q", "--bare"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    let link = fs.join("../bin/ssh");
    let clone = Command::new("git")
        .args([
            "clone",
            "-q",
            &format!("ssh://{dest}:{}{}", s.port, repo.display()),
        ])
        .arg(w.d.home.join("cloned"))
        .env("GIT_SSH_COMMAND", &link)
        .env("DINE_RUN", fs.join("run/dine"))
        .output()
        .unwrap();
    assert!(
        clone.status.success(),
        "{}",
        String::from_utf8_lossy(&clone.stderr)
    );
    assert!(w.d.home.join("cloned/.git").is_dir());

    // The signature is logged: key, sandbox, host, user and time.
    let uses = match w
        .d
        .request(dine_proto::Request::SshUseList { key: None })
        .await
    {
        dine_proto::Response::SshUses { uses } => uses,
        other => panic!("{other:?}"),
    };
    let u = &uses[0];
    assert_eq!(
        (u.key.as_str(), u.host.as_deref(), u.port, u.user.as_deref()),
        ("lab", Some("127.0.0.1"), Some(s.port), Some(me().as_str()))
    );
    assert_eq!(u.workspace, id.workspace.to_string());
    assert_eq!(u.refused, None);
    assert!(u.at_ms > 0);
    let log = String::from_utf8_lossy(&w.d.cli(&["ssh-key", "log", "lab"]).stdout).into_owned();
    assert!(
        log.contains("signed")
            && log.contains(&format!("{}@127.0.0.1:{}", me(), s.port))
            && log.contains(&id.workspace.to_string()),
        "{log}"
    );

    // A port the key's hosts do not name: refused before anything connects.
    let (code, _, err) = finish(sandbox_ssh(&guest, &fs, &["-p", "1", &dest, "true"]));
    assert_eq!(code, 255);
    assert!(err.contains("no SSH key granted"), "{err}");
    // Options that would run things on the host are refused.
    let (code, _, err) = finish(sandbox_ssh(
        &guest,
        &fs,
        &["-o", "ProxyCommand=touch /tmp/x", &dest, "true"],
    ));
    assert_eq!(code, 255);
    assert!(err.contains("does not take"), "{err}");

    // Nothing of the key is anywhere in the sandbox.
    let value = common::state_db(&w.d.home)
        .credential_get("lab")
        .unwrap()
        .unwrap()
        .value;
    let seed = data_encoding::BASE64
        .decode(value.strip_prefix("ed25519:").unwrap().as_bytes())
        .unwrap();
    assert_eq!(anywhere(&fs, &seed), Vec::<PathBuf>::new());
    assert_eq!(anywhere(&fs, value.as_bytes()), Vec::<PathBuf>::new());
    assert_eq!(anywhere(&fs, b"PRIVATE KEY"), Vec::<PathBuf>::new());

    // Taking the key away ends a running login within seconds.
    let long = sandbox_ssh(&guest, &fs, &["-p", &port, &dest, "sleep 30; echo late"]);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let started = Instant::now();
    w.d.cli(&["cred", "revoke", &id.workspace.to_string(), "lab"]);
    let (code, out, err) = finish(long);
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "the login outlived the grant"
    );
    assert_ne!(code, 0);
    assert!(!out.contains("late"), "{out}");
    // Revoking rebuilds the sandbox, which ends its relay and every login.
    assert!(err.contains("dined closed the connection"), "{err}");
}
