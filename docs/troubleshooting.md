---
title: Troubleshooting
weight: 3
description: Symptom, cause and fix for the problems people meet, and where to look first.
---

# Troubleshooting

## Look here first

```sh
dine doctor
```

It checks that `dined` answers, that memory is not short and that the disk is not low, names the problem, and exits 1 when something needs you. Then:

| Where | What it tells you |
| --- | --- |
| `journalctl --user -u dined -n 100` (Linux), `~/Library/Logs/dine/dined.log` (Mac) | What `dined` is doing, and why it failed. |
| `dine ls` | Every sandbox and agent, with its state and any failure note. |
| `dine logs WS` | The full log of a sandbox's last failure: the command dinery ran, what it printed, and the end of the sandbox's own logs. Also **Show full log** in the app. |
| `dine machine check` | What this machine lacks as the control plane or a worker, with the command that fixes each. |
| `dine relay check` | What a self-hosted relay is missing (on the relay's host). |

## Install

| Symptom | Cause | Fix |
| --- | --- | --- |
| `/dev/kvm is not usable by <you>` | Your user cannot read and write `/dev/kvm`. | `sudo usermod -aG kvm $USER`, log out and in, run the installer again. |
| `this machine has no KVM ... run the installer as root` | No KVM, so sandboxes run with gVisor, which needs root. | Run the installer as root, or use a machine with KVM (for a VM, turn on nested virtualisation). |
| `<file> does not match its pinned checksum` | The download was corrupted or changed. | Try again. If it persists, report it ([SECURITY.md](../SECURITY.md)). |
| `curl: (22) ... 404` | No release is published at that address. | [Install from a checkout](install.md#install-from-a-checkout). |
| `dine: command not found` | `~/.local/bin` is not on your `PATH`. | Add it to your shell's `PATH`. |
| `dined did not start` | `dined` exited at start. | Read the log (above). |
| `Note: could not enable lingering` | systemd stops your user services when you log out. | `sudo loginctl enable-linger $USER`, once. |

## `dined` and the CLI

| Symptom | Cause | Fix |
| --- | --- | --- |
| `cannot reach dined at ...: Is it running?` | `dined` is stopped, or the CLI looks for its socket elsewhere (a different `DINE_HOME` or `XDG_RUNTIME_DIR`). | `systemctl --user start dined`, then read its log if it stops again. |
| `dined is restarting; try again in a few seconds` | `dined` is being restarted (an update or a role change). | Wait, then run the command again. Agents keep running. |
| `PROBLEM  memory is short` | Running sandboxes hold most of what the machine can give them. | Pause idle sandboxes (`dine pause`), stop one (`dine stop`), or shrink one (`dine set WS --memory`). |
| `PROBLEM  disk is low` | Free disk fell below 10% (at most 20 GB). New sandboxes are refused near the floor; running agents go on. | Free space. `dine doctor` lists the biggest folders. |
| `--on is for commands that ask a machine's dined` | The command sets up or checks this computer, so it cannot run on another machine. | Run it on that machine. |
| `no machine X in this fleet (see dine fleet)` | The name or id given to `--on` is not a machine of the fleet. | Use a name or id from `dine fleet`. |

## Starting agents

| Symptom | Cause | Fix |
| --- | --- | --- |
| `... cannot back a sandbox of ...` | Not enough memory on the machine for the size asked. | Pause or stop a sandbox, or ask for less memory (`--memory`). |
| `... no new sandbox until its owner frees space` | The machine's disk is near its floor. | Free space on that machine. |
| `this machine runs sandboxes with gVisor (it has no KVM), which cannot keep credentials out of the sandbox yet` | gVisor machines refuse credentials. | Start with `--no-creds`, or use a machine with KVM. |
| `the control plane X cannot be reached` | The control plane machine is down or unreachable. Running agents keep running; starting agents and changing fleet settings need it. | Bring that machine back. `dine machine check` on a worker says whether it answers. |
| `this fleet has no control plane` | No machine holds the fleet's state yet. | `dine machine set --control-plane` on one machine. |
| A named `--cred` is refused on a worker | A worker's own command line cannot prove who asked, so it may not grant credentials. | Run `dine device key` once on that machine, start from the app, or start the agent on the control plane. [control-plane.md](control-plane.md#the-grant-ledger) |
| The agent starts but cannot reach a site | The sandbox's network rules block it. | `dine net show WS`, then `dine net allow WS HOST`. |
| A credential does not work in the sandbox | It is not granted to this sandbox, or the request goes to a host or header it is not granted for. | `dine cred ls`, `dine cred grant WS NAME`, and check the credential's hosts. |

## Running agents

dinery recovers most crashes by itself; [recovery.md](recovery.md) says how for each.

| Symptom | Cause | Fix |
| --- | --- | --- |
| The agent shows **Cut short** | Its turn ended early: an API error, a crash, a restart or a stall. dinery never types into an agent on its own. | Read why on the agent, then press **Ask it to continue**. |
| The agent shows **Needs you** | dinery restarted it three times within 30 minutes, or could not start it again. | Read the note, fix the cause (often memory: **Give it more memory**), then press **Recover**. |
| The agent shows **Stalled** | It reported working but made no progress for the stall window (3 minutes): its screen changed only in its spinner and timer, and the tool it runs used no CPU and wrote nothing. Its reason names the tool. | Look at its terminal (`dine screen AGENT` prints why). If the tool hangs, press **Interrupt** in the app or run `dine interrupt AGENT`: it sends Esc, as you would. Change the window in Settings > Machines. |
| The terminal says the session does not answer | The agent's terminal session is gone. | Wait for the watchdog to start it again, or press **Recover**. **Show full log** has the detail. |
| A sandbox shows **failed** | Its VM would not boot. | **Show full log** (or `dine logs WS`), then **Recover**. Its files stay downloadable with **Download files**. |
| Files seem lost after a crash | Files and conversations live on the sandbox's disk, and checkpoints are copied to the host. | **Restore checkpoint** lists every checkpoint, newest first. |

## Phones, browsers and previews

| Symptom | Cause | Fix |
| --- | --- | --- |
| The phone or browser cannot reach the machine | The machine cannot reach its relay, or the app has an old machine list. | Look for relay errors in `dined`'s log. With your own relay, `dine relay check` on its host. Load a fresh `config.json` (`dine web-config`). |
| The sign-in screen does not move on | The device's code or key has not been approved yet. | Approve the code on a signed-in device, or run `dine device approve CODE` on the machine. [pairing.md](pairing.md) |
| `this device was removed from the fleet` | The device was revoked. A revoked key can never come back. | The device must sign in again with a new key. |
| A preview page loads without scripts or images, or live reload does not work | Previews in a browser go through a service worker, which cannot carry WebSockets or cookies. | Use `dine open WS PORT` on a computer, or a preview domain. [previews.md](previews.md) |

## Still stuck

Open an issue at https://github.com/aktech/dinery/issues with what you ran, what you saw and the output of `dine doctor` and `dine logs WS`. Leave out secrets: the logs never hold credential values, but check before you paste. For a security problem, follow [SECURITY.md](../SECURITY.md) instead.
