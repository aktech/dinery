---
title: Credential plug-ins
weight: 28
description: Add your own login proxy for a protocol dinery cannot swap a header in (Redis AUTH, MySQL, LDAP, SMTP), without the secret ever entering a sandbox.
---

# Credential plug-ins

Most credentials reach a service in an HTTP header, which dinery swaps on the host. Some protocols log in inside their own session instead: Redis `AUTH`, MySQL's handshake, MongoDB SCRAM, an LDAP bind, SMTP `AUTH`, a custom TCP protocol. For those, the machine's owner installs a **credential plug-in**: a program that logs in to the service for a sandbox and relays the session. The sandbox gets a placeholder; the real secret goes only to the plug-in, on the host.

This page shows how to use one (the Redis plug-in that ships with dinery), then the contract a plug-in follows, so you can write your own.

## Use the Redis plug-in

At the end of these steps an agent runs `redis-cli -u "$REDIS_URL"` and is logged in to your Redis as the user you chose, while its sandbox holds only a placeholder.

1. Build the plug-in and install it. Installing is for the owner at the machine only, like mounting a host folder; a phone or the web app cannot do it.

   ```sh
   cargo build --release -p dine-cred-plugin --bin dine-redis-plugin
   dine cred-plugin install plugins/redis --exec target/release/dine-redis-plugin --upstream cache.internal.example.com:6379
   ```

   `--upstream` (repeat it) replaces the manifest's list of where the plug-in may connect. `--name` and `--port` install it a second time for another server. `dine cred-plugin ls` lists what is installed, with each plug-in's digest.
2. Store a credential for it. Plain fields go on the command line; the password is read from standard input:

   ```sh
   dine cred-plugin add cache --plugin redis --field host=cache.internal.example.com --field port=6379 --field user=agents < password.txt
   ```

3. Grant it like any credential:

   ```sh
   dine new --agent claude --cred claude --cred cache "how many keys match session:*?"
   ```

**What you should see:** inside the sandbox, `/etc/profile.d/dine-plugins.sh` sets `REDIS_URL_CACHE` (and `REDIS_URL` for the first one), `redis://agent:dine-plugin-...@127.0.0.1:6379/0`. `redis-cli -u "$REDIS_URL" ACL WHOAMI` answers `agents`. `CONFIG GET requirepass` is refused and ends the session.

Every session is one line of the sandbox's audit log (`dine audit WS`): the credential, where the plug-in connected, bytes each way and how it ended. `dine cred revoke WS cache` ends its sessions and stops its process at once; so does `dine cred-plugin rm redis` for every sandbox.

`plugins/python` holds the same plug-in written in Python, as an example of the Python SDK.

## The contract

1. **The owner installs it.** A plug-in is a folder with an executable and a manifest (`dine-plugin.json`). Installing copies the folder into dinery's data directory, never following a link, and pins it with a SHA-256 of every file, checked before every start and restart: a changed copy does not run. Only the owner at the machine may install or remove one (`cred_plugin_install`, `cred_plugin_remove` are `local` in the [API](api.md)). Devices, signed-in people and agents cannot.
2. **One process per sandbox and credential.** `dined` starts the plug-in on the machine that runs the sandbox, outside it, confined (below), with a socket to `dined` on fd 3 and nothing else. The real secret arrives in a message on that socket, never in its arguments or environment, which other processes can read. Each connection a client in the sandbox makes to the plug-in's port arrives as a socket of its own, carried over the pipe `dined` already holds into the sandbox, the same way the Postgres proxy's connections arrive. The plug-in has no other way to reach the sandbox.
3. **The sandbox holds a placeholder.** Each sandbox and credential has its own (`dine-plugin-` and 40 hex digits, derived from a key only `dined` holds). The sandbox finds it in the manifest's variable. The plug-in checks it, in constant time, before it does anything for the client.
4. **The plug-in decides, and `dined` enforces where it goes.** Target, identity and session settings come from the credential, never the client. The plug-in makes no connection itself: it asks `dined`, which connects only to the manifest's upstreams, only while a session of the plug-in is open. The plug-in must never write the secret toward the sandbox; `dined` also cuts a session whose bytes toward the sandbox hold a secret.
5. **Revoking ends it.** Revoking the grant, changing the credential, removing the plug-in or stopping the sandbox kills the process and its live sessions at once. Each session ends with one audit line: start, end, bytes each way, the credential's name and its upstream connections. Never a value.
6. **A versioned wire protocol**, below, with SDKs in Rust (`crates/dine-cred-plugin`) and Python (`plugins/python/dine_plugin.py`).

## The manifest

`dine-plugin.json` in the plug-in's folder:

```json
{
  "manifest": 1,
  "name": "redis",
  "protocol": "redis",
  "exec": "dine-redis-plugin",
  "port": 6379,
  "fields": [
    {"name": "host"},
    {"name": "port"},
    {"name": "user", "required": false},
    {"name": "password", "secret": true}
  ],
  "upstreams": ["cache.internal.example.com:6379"],
  "env": "REDIS_URL",
  "url": "redis://agent:{placeholder}@127.0.0.1:{port}/0"
}
```

| Key | What it is | Rules |
| --- | --- | --- |
| `manifest` | The format version. | `1`. Unknown keys are refused. |
| `name` | What credentials and the CLI call it. | 1 to 32 lowercase letters, digits and dashes, starting with a letter. |
| `protocol` | For people and the audit log. | Same as `name`. |
| `exec` | The program, relative to the folder. | No `/` at the start, no `..`; letters, digits, `.`, `_`, `-`. Must be executable. |
| `port` | The port on 127.0.0.1 inside the sandbox. | 1024 or more, not 7480 to 7489 (dinery's own) or 9222 (Chrome). Two installed plug-ins cannot share one. |
| `fields` | What a credential holds: `name`, `secret` (default false), `required` (default true), `description`. | 1 to 16, unique, lowercase with `_`; at least one secret. Plain values up to 1 KiB, secrets up to 16 KiB. |
| `upstreams` | Where `dined` may connect for it: `host:port`, `*.domain:port` (two labels or more under the `*`), or an IP address (`[v6]:port`). | 1 to 32. No bare `*`. |
| `env`, `url` | The variable the sandbox gets, and its value. `{placeholder}`, `{port}` and `{credential}` are filled in. | Together or not at all. `env` is uppercase and ends in `_URL`, and is none dine or agents' tools use for something else (`DATABASE_URL`, `*_BASE_URL`, `*_INDEX_URL`, `*_API_URL`, `ANTHROPIC_*`, `OPENAI_*`, `PIP_*` and the like). `url` holds `{placeholder}`, only URL characters, and points at `127.0.0.1:{port}` or `localhost:{port}`: the plug-in, and nothing else. |

The sandbox gets `<env>_<CREDENTIAL>` for each credential and `<env>` for the first. One credential per plug-in per sandbox: install the plug-in again under another name and port for a second one.

## The wire protocol

Fd 3 is a Unix `SOCK_SEQPACKET` socket to `dined`. Each packet is one JSON object (at most 64 KiB) with a `type`. A packet that hands over a socket carries exactly one, as `SCM_RIGHTS`. A plug-in sends `dined` no descriptors.

| From | Message | Meaning |
| --- | --- | --- |
| dined | `{"type":"hello","versions":[1],"capabilities":["dial"]}` | The first message: the wire versions and capabilities `dined` offers. |
| plug-in | `{"type":"hello","version":1,"capabilities":["dial"]}` | One offered version, and the capabilities it uses (a subset). Anything else and `dined` stops it. |
| dined | `{"type":"start","credential":"cache","sandbox":"...","placeholder":"dine-plugin-...","fields":{...},"secrets":{...}}` | The one credential it serves, with the real secrets. |
| plug-in | `{"type":"ready"}` | It serves connections from now on. |
| dined | `{"type":"conn","conn":7}` + a socket | A client in the sandbox connected: a connected `AF_UNIX` stream socket, blocking. |
| plug-in | `{"type":"dial","dial":1,"conn":7,"host":"h","port":6379}` | Connect to `h:6379` for session 7. |
| dined | `{"type":"dialed","dial":1}` + a socket, or `{"type":"dialed","dial":1,"error":"why"}` | The connected TCP socket (blocking), or why there is none. |
| plug-in | `{"type":"end","conn":7,"reason":"refused CONFIG"}` | How session 7 ended, one line for the audit log (200 characters, secrets removed). |
| plug-in | `{"type":"fatal","message":"why"}` | It cannot go on; `dined` logs why and stops it. |
| dined | `{"type":"shutdown","reason":"why"}` | Stop; `dined` kills the process shortly after. End of file on fd 3 means the same. |

Hello and start must each be answered within 15 seconds. A plug-in serves at most 64 sessions at once. A dial for a session that is not open, a ninth dial in one session, a packet that is not one of these messages, or one out of turn stops the plug-in. One that exits on its own is started again for the next connection, at most every 2 seconds.

**Versioning.** `dined` offers every wire version it speaks; the plug-in picks one. A new message or field comes with a new version or a new capability, so an old plug-in keeps working with a newer `dined` as long as that offers the old version.

## What a plug-in runs with

`dined` runs as its owner's user and cannot switch to another user without root, so a plug-in runs as that user, confined by the kernel before it starts (`crates/dine/src/confine.rs`):

- **Files** (Landlock): it may read and run what is in its own folder and the system's read-only folders (`/usr`, `/bin`, `/lib*`, `/etc`, `/opt`, `/nix/store`), and `/dev/null` and `/dev/urandom`. Nothing else: not the owner's home, not dinery's data or keys, not `/proc`. It cannot write any file, and (seccomp, since Landlock does not cover these) cannot change any file's mode, owner, times, extended attributes or length.
- **Network**: it cannot make a socket of its own (seccomp), so it cannot reach anything but what `dined` hands it. With Landlock ABI 4 it also cannot bind or connect TCP.
- **Other processes**: it cannot start one, trace one, read another's memory, take another's descriptors, signal one but itself (directly or through I/O signals: `F_SETOWN`, `F_SETSIG`, `FIOSETOWN`), change another's limits or scheduling, or undo what `dined` set for it (`prctl` death signal and dumpable). Landlock ABI 6 also scopes signals.
- At most 2 GiB of memory (`RLIMIT_DATA`), 1024 descriptors, no core dumps (`RLIMIT_CORE` of 1, which a core pipe such as apport also honours), no new privileges, its own session. It dies when `dined` dies: one thread that lives as long as `dined` starts every plug-in, because the kernel's death signal follows the thread that forked.
- Its environment is `PATH=/usr/bin:/bin` and `LANG=C.UTF-8`; its working directory is its folder; standard input is empty; what it prints is logged by `dined` with its secrets replaced by `[secret]`.

A machine without Landlock (Linux before 5.13, or a kernel without it among its security modules) runs no plug-in, and macOS runs none yet; `dined` says so in the session's audit line.

A plug-in written in a scripting language needs its interpreter under the system folders (`/usr/bin/python3`, not one in your home).

## Security model

**What a plug-in is trusted with**: the secrets of the one credential it serves, for one sandbox, and the bytes of that sandbox's sessions. Install only plug-ins you would trust with those secrets: a plug-in could misuse the secret against its own upstreams.

**What it is not trusted with**: anything else. It cannot read other credentials, dinery's data or your files, cannot reach the network except its manifest's upstreams through `dined`, cannot reach the sandbox except through the sessions `dined` hands it, and cannot outlive its grant. Where it may connect is `dined`'s decision, not the plug-in's: a name in the manifest that resolves to a link-local address, a cloud metadata service (`169.254.169.254`, `fd00:ec2::254`, `100.100.100.200`, also through NAT64), a multicast or unspecified address, or to loopback when the upstream does not name the machine itself, is refused. Each session's audit line lists every connection it asked for, made or refused. The plug-in's port is never offered as a preview, like dinery's own ports.

**A malicious plug-in** could send its secret to one of its upstreams, or write it toward the sandbox disguised (encoded). `dined` cuts a session, and kills the plug-in, when the secret (8 bytes or longer) appears as it is in bytes going to the sandbox. It holds back for a moment any tail that may begin one, and remembers the last bytes the plug-in sent in any of its sessions, so a secret split by a pause or across two sessions is found too; only part of it can have got through. It cannot see an encoded copy. Review a plug-in's code and keep its upstreams narrow. A plug-in can still tell which files exist under folders it may not read (Landlock does not hide names from `stat`).

**A malicious client in the sandbox** holds only its placeholder, which opens nothing but its own sandbox's plug-in (another sandbox's placeholder is refused). It cannot choose the target or the identity, cannot make the plug-in connect anywhere outside the manifest, and gets refused by the plug-in when it asks to change the session's identity or read server secrets. The upstream's own permissions are still the first guard: give the plug-in's account the least access the work needs. A plug-in's filter is a second layer; the Redis one refuses scripts and functions too, since they run commands it never sees, and [plugins/redis/README.md](https://github.com/aktech/dinery/blob/main/plugins/redis/README.md) has the ACL to give its user.

## Write one

A plug-in does five things: answer `dined`'s hello, take its credential, then for each connection check the placeholder, ask `dined` for the upstream connection and log in with the real secret, and relay without letting the client change who it is.

In Rust, with the SDK in `crates/dine-cred-plugin`:

```rust
use dine_cred_plugin::{connect, placeholder_ok};
use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let (plugin, start) = connect()?;
    let host = start.fields["host"].clone();
    plugin.serve(move |mut s| {
        let mut line = [0u8; 64];
        let n = s.client.read(&mut line).unwrap_or(0);
        if !placeholder_ok(line[..n].trim_ascii(), &start.placeholder) {
            s.end("wrong placeholder");
            return;
        }
        let Ok(mut up) = s.dial(&host, 1234) else {
            s.end("upstream unreachable");
            return;
        };
        // Log in with start.secrets["password"] here, then relay.
        let _ = up.write_all(b"...");
        s.end("done");
    })
}
```

In Python, with `plugins/python/dine_plugin.py` copied next to your program:

```python
#!/usr/bin/env python3
import dine_plugin

plugin, start = dine_plugin.connect()

def handle(session):
    given = session.client.recv(64).strip()
    if not dine_plugin.placeholder_ok(given, start.placeholder):
        session.end("wrong placeholder")
        return
    upstream = session.dial(start.fields["host"], 1234)
    # Log in with start.secrets["password"] here, then relay.
    session.end("done")

plugin.serve(handle)
```

`crates/dine-cred-plugin/src/redis.rs` and `plugins/python/redis_plugin.py` are complete plug-ins to start from. Test yours the way they are tested: play `dined` on a `socketpair(AF_UNIX, SOCK_SEQPACKET)` and run against a real server. A plug-in that ships in `plugins/` must also have a case in `crates/dine/tests/no_secrets_inside.rs` that logs in to a real server through it with only the placeholder inside the sandbox; the test fails until it has one.

## Postgres, built in

The Postgres proxy (`crates/dine/src/pg_proxy.rs`, [Databases](databases.md)) is the same design built into `dined`, so it keeps its own code for now:

| Contract | Postgres |
| --- | --- |
| Installed by the owner | Built in; `dine db add` stores the credential. |
| One process per sandbox and credential | One proxy per sandbox, in `dined`, serving each database granted. |
| Secret delivered privately | The password stays in `dined`'s memory. |
| Connections over the sandbox's pipe | The same pipe, on port 7484. |
| Placeholder per sandbox | `dine-pg-` and 40 hex digits; the proxy finds the database by it. |
| Target and identity from the credential | User, database and host from the credential; only five startup parameters pass. |
| Upstreams enforced by dined | It connects to the credential's host, from a machine on the credential's network. |
| Revocation | Taking the grant away ends its sessions and cancels what they run. |
| Audit | One line per session, with statements and refusals. |

## Limits

- Linux with Landlock only, for now.
- One credential per plug-in per sandbox; install a second copy under another name and port for more.
- The Redis plug-in connects without TLS; use it for a server on a private network.
- A plug-in sees the real secret: dinery cannot stop a plug-in you install from misusing it against its own upstreams.

## Related

- [Credentials](concepts/credentials.md)
- [Databases](databases.md)
- [Security model](security-model.md)
