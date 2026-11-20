---
title: SSH keys
weight: 10
description: Let agents run commands over ssh and use git over SSH with your key, without the key entering the sandbox.
---

# SSH keys

At the end of this guide an agent can run `ssh user@host command` and `git clone git@host:team/repo.git` with an SSH key, while the key never enters its sandbox.

`dined` keeps the key and makes every login itself, on the machine that runs the sandbox. The sandbox sends only the command and its input, and gets back only the output and exit code ([credentials](concepts/credentials.md)).

## Prerequisites

- OpenSSH 8.9 or later (`ssh` and `ssh-keyscan`) on each machine that runs sandboxes.
- An account on the remote host for the agent, with the least access the work needs: a git-only account, or a forced command in `authorized_keys`. The agent can run anything that account allows.

## Steps

1. Make a new key, saying where it may log in:

   ```sh
   dine ssh-key gen lab --host alice@server.example.com --label "Build server"
   ```

   It prints the public key, one `authorized_keys` line.
2. Add that line to `~/.ssh/authorized_keys` of the account on the host.
3. Pin the host's key, so logins go only to the real host. Copy the host's key yourself (the first two words of `/etc/ssh/ssh_host_ed25519_key.pub` on the host):

   ```sh
   dine ssh-key pin lab server.example.com --key "ssh-ed25519 AAAA..."
   ```

   Without `--key`, dinery asks the host from this computer. Without pinning at all, the first login trusts whatever key the host answers with.
4. Grant the key to an agent:

   ```sh
   dine new --agent claude --cred claude --cred lab "check the disk space on server.example.com"
   ```

**What you should see:** inside the sandbox, `ssh alice@server.example.com df -h` prints the host's disk space. `dine ssh-key log lab` lists the login as `signed`.

In the app: **Settings**, **Credentials**, **Add credential**, **SSH key**, then **Generate** or **Import**.

## Import a key you have

```sh
dine ssh-key add lab --file ~/.ssh/id_ed25519 --host git@git.example.com
```

The file must be an OpenSSH private key holding one Ed25519 key; RSA and ECDSA keys are refused (make a new one with `ssh-keygen -t ed25519`). A passphrase is asked for once, used to open the key, and not kept.

## Hosts

Each host is `[user@]host[:port]`, and a key logs in only where its hosts allow:

| Pattern | Matches |
| --- | --- |
| `server.example.com` | That name only |
| `*.lab.example.com` | Any name ending in `.lab.example.com` |
| `10.0.0.20`, `[2001:db8::1]:2222` | That address |
| `10.0.0.0/24` | Any address in the range |

The port is 22 unless given. With a user, only that account; without one, any account. A name pattern matches only a login that names the host, and an address pattern only one that gives an address: `ssh nas.example.com` does not match `10.0.0.0/24`.

Replace a key's hosts (the change applies to the next login, with no restart):

```sh
dine ssh-key hosts lab alice@server.example.com 10.0.0.0/24
```

## Host keys

When a host's key changes, its logins are refused. If the change was on purpose (the host was reinstalled), forget the old key and pin the new one:

```sh
dine ssh-key unpin lab server.example.com
dine ssh-key pin lab server.example.com --key "ssh-ed25519 AAAA..."
```

## What ssh accepts and refuses

Inside the sandbox, `ssh [options] destination [command...]` works with `-p`, `-l`, `-t`, `-n`, and a few harmless options git and scripts pass. Refused, with the reason: port forwarding (`-L`, `-R`, `-D`), agent forwarding (`-A`), jump hosts (`-J`), other keys or configs (`-i`, `-F`), and any `-o` that could run a command, such as `ProxyCommand`. There is no `scp` or `sftp`.

## Audit and revoke

- `dine ssh-key log` lists every signature made or refused (time, key, host, sandbox, machine).
- `dine cred revoke <workspace> lab` takes the key from a sandbox, ending its logins.
- `dine ssh-key rm lab` deletes a key no sandbox holds.
- `dine ssh-key ls` lists keys with their hosts and pinned host keys.

## Related

- [Credentials and connectors](connectors.md)
- [Credentials](concepts/credentials.md)
