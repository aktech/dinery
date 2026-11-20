---
title: Machines and fleets
weight: 5
description: "Every computer that runs dined is a machine; your machines and signed-in devices together are a fleet."
---

# Machines and fleets

A **machine** is a computer you own that runs `dined`: a Linux box, a laptop, a cloud server or an Apple-silicon Mac. Its [sandboxes](sandboxes.md) and their disks stay on it.

A **fleet** is your machines and your signed-in [devices](devices.md) together. Install dinery on one computer and it is a fleet of one. Add more machines and every device sees every machine's agents, with no new sign-in; **New agent** lets you pick where each one runs.

```sh
dine invite          # on a machine of the fleet: prints a dine join line
dine join <token>    # on the new machine
```

An invite works once and for 10 minutes. `dine fleet` lists the machines and devices. `dine machine rename` names a machine. `dine revoke <id>` removes a machine for good; only the owner at a machine can do that, never a device.

## How the fleet knows who belongs

Membership is a log of signed entries: "machine A added machine B", "machine A added device C", "remove D". Only machines sign entries. Machines share the log with each other every 30 seconds and whenever it changes, so a removal reaches every machine within seconds and closes the removed key's connections. Every connection checks the other end's key against this log before it reads a request; a key not in it may only ask to join, with an invite or a sign-in code.

## The control plane

One machine of the fleet is the **control plane**: by default the first one, or whichever you choose with `dine machine set --control-plane`. It keeps what you set up once for the whole fleet in one encrypted database: credentials, connectors, your agent profile, schedules and workflows. The other machines are **workers**. A worker asks the control plane for what a sandbox needs when it starts it (only the credentials granted to that sandbox) and keeps them in memory, not on disk. Schedules fire on the control plane, which picks the machine with the most free memory. If the control plane is down, agents keep running everywhere, but starting new ones and changing settings wait for it. Back up its key file, `~/.config/dine/db.key`: without it the stored credentials cannot be read.

## Read more

- [Quick start: add a second machine](../quickstart.md#add-a-second-machine-later).
- [The control plane](../control-plane.md): setting it up, moving it, what lives where.
- [Architecture](../internals.md#fleet): the fleet log and the protocols.
- [Self-hosting](../self-hosting.md): fleets, backups and ports.
