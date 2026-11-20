---
title: What is dinery
weight: 1
description: "Run coding agents safely on your own machines."
---

# What is dinery

dinery runs coding agents (Claude Code, Codex and others) in sandboxes on computers you own. You start, watch and answer them from a browser, a desktop app, your phone or a terminal, and they keep working when you close the lid.

New here? Go to the [quick start](quickstart.md): one computer, from nothing to your first agent.

## What dinery does

**Every agent gets its own sandbox.** Each sandbox is a small virtual machine with its own Linux kernel, on machines with KVM or on an Apple-silicon Mac. It reaches the internet but not your computer or your home network, and none of your folders are inside it unless you mount one. On Linux machines without KVM (most cloud servers), sandboxes run with gVisor instead, a weaker boundary. See [Sandboxes](concepts/sandboxes.md).

**Any agent, or any command.** Claude Code, Codex, Pi, Gemini CLI, opencode, aider, Cursor CLI, Amp, GitHub Copilot CLI and more come ready to start; anything else runs as a plain command. dinery tracks whether each agent is working or waiting for you, and resumes it after a restart. See [Agents](concepts/agents.md).

**Your tokens never enter the sandbox.** The agent sees a placeholder. When it calls GitHub or its model provider, your machine swaps the placeholder for the real token on the way out, and only for the services that token is meant for. See [Credentials](concepts/credentials.md).

**Use it from any screen.** The same app runs in a browser, as a desktop app on a Mac or Linux, and as an iPhone app. Each device signs in once with a short code you approve. Answer an agent from your phone, then pick up the same terminal on your laptop. See [Devices and sign-in](concepts/devices.md).

**A fleet of your machines.** Add a second computer with `dine invite` and `dine join`. Every device sees every machine's agents, and you choose where each new agent runs. One machine keeps the credentials and settings for all of them. See [Machines and fleets](concepts/machines.md).

**Work on a schedule.** A schedule starts an agent every morning, or once at a set time. A workflow is a saved agent with fixed settings: which agent, which credentials, which websites it may reach. Agents can also start other agents, when you allow it. See [schedules](schedules.md) and [workflows](workflows.md).

**No account, no telemetry, no open ports.** There is no dinery account and no hosted service. dinery sends no usage data. Your machines connect out, so nothing needs a port opened: devices and machines talk end to end encrypted, directly where they can and through a relay where they cannot, and the relay sees only encrypted bytes. See [Relays](concepts/relays.md) and [security](security.md).

## How it fits together

```mermaid
flowchart TB
  devices[Your phone, browser or desktop app]
  relay[Relay: passes encrypted bytes]
  dined[dined on your machine: swaps placeholders for real tokens]
  sandbox[Sandboxes, one agent or more in each]
  api[GitHub, model provider]
  devices --> relay --> dined
  dined --> sandbox
  sandbox -. placeholder .-> dined
  dined -- real token --> api
```

## The pieces

- **`dined`**: the program that runs on each of your machines. It starts sandboxes, keeps your credentials and answers your devices. It is the `dine daemon` command, kept running by systemd on Linux and launchd on a Mac.
- **`dine` CLI**: the `dine` command. It talks to `dined` on the same machine (`dine new`, `dine ls`, `dine cred add`).
- **The apps**: one web app, served by `dine app` in a browser, wrapped as the Mac and Linux desktop apps and the iPhone app. See the [desktop app](desktop.md) and the [iPhone app](ios.md).
- **Sandbox**: a small virtual machine where agents run, with its own disk and network rules. [Sandboxes](concepts/sandboxes.md).
- **Agent**: a coding agent program running in a sandbox, with its own terminal. [Agents](concepts/agents.md).
- **Machine**: a computer you own that runs `dined`. [Machines and fleets](concepts/machines.md).
- **Fleet**: your machines and signed-in devices together. One machine, the control plane, keeps the credentials and settings. [Machines and fleets](concepts/machines.md).
