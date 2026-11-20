---
title: Network audit
weight: 10
description: "A log, on your machine, of every outbound call a sandbox makes: where it went and with which credential, never what it carried. Off by default; Linux only."
---

# Network audit

With the network audit on, the machine that runs a sandbox records every outbound call the sandbox makes: where it went, when, how much it sent and received, and the name of the credential dinery put in. It never records what a call carried: no header values, bodies, cookies, query values or tokens.

**It is off by default, and Linux only.** Turn it on for `dined` with `DINE_NET_AUDIT=1` ([how to set a variable for `dined`](../reference/environment.md#how-to-set-one-for-dined)); sandboxes made after that are logged. On a Mac the variable is ignored. Without it, nothing is logged, and a sandbox's [network rules](sandboxes.md#what-a-sandbox-can-and-cannot-reach) and [credential placeholders](credentials.md) work the same.

## What is recorded

- **Connections:** destination address, port and host name, bytes each way, how long it lasted.
- **Requests dinery reads:** for calls it put a credential into, the method, the path with every query value replaced, the status and the credential's name.
- **DNS questions** and their answers.
- **Refusals:** what dinery blocked, and why.

## Reading it

```sh
# This machine's sandboxes, the last two hours, newest last
dine audit net --since 2h
# Calls to GitHub, counted per hour and sandbox, on every machine
dine audit net --host api.github.com --summary --fleet
# Check the log has not been changed
dine audit verify
```

`dine audit net` also filters by `--sandbox`, `--user`, `--cred`, `--blocked` and `--kind`. The owner sees every sandbox's calls; a person signed in to the fleet sees only their own sandboxes'.

The log stays on the machine, in `dined`'s data directory. Each line holds a hash of the one before it, so `dine audit verify` shows a line that was changed, removed or added.

## What it does not cover

- Calls a sandbox's network rules refuse before they leave (a denied host, ping) are not logged.
- On Linux without KVM (gVisor sandboxes) it has not run yet.
- Someone who can write `dined`'s data directory can cut off the newest lines.

## Read more

- [Sandboxes](sandboxes.md): what a sandbox can reach.
- [Credentials](credentials.md): the placeholders the log names by credential.
