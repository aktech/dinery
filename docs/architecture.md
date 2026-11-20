---
title: Overview
weight: 1
slug: overview
description: The pieces of dinery, how they talk, and what happens when you start an agent or an agent uses a credential.
---

# Architecture overview

dinery runs coding agents in sandboxes on machines you own, and lets you drive them from any screen. This page names each piece, shows how they connect, and follows two requests end to end. The [security model](security-model.md) says what each piece is trusted with; [internals](internals.md) has the detail.

## The pieces

```mermaid
flowchart TB
  subgraph screens["Your screens"]
    APP["Web, desktop and iPhone app"]
    CLI["dine CLI"]
  end
  RELAY(["Relay<br/>forwards encrypted packets"])
  subgraph fleet["Your machines (the fleet)"]
    CP["dined on the control plane<br/>holds the fleet's settings and secrets"]
    W["dined on a worker"]
  end
  subgraph box["A sandbox (one per workspace)"]
    G["dine-guest"]
    AG["The agent: Claude Code, Codex, Pi..."]
  end
  APP -- "QUIC, end to end encrypted" --> RELAY
  RELAY --> CP
  RELAY --> W
  CLI -- "local socket" --> W
  W <-- "fleet sync" --> CP
  W -- "starts, attaches, tunnels" --> G
  G --- AG
```

| Piece | What it is |
| --- | --- |
| **`dined`** | The daemon on each machine (`dine daemon`). It runs as your user, as a systemd user service on Linux or a launchd agent on a Mac. It starts and watches sandboxes, checks every request, and keeps the machine's state in `~/.local/share/dine`. |
| **`dine` CLI** | The same `dine` binary. On the machine it talks to `dined` over a Unix socket; with `--on MACHINE` it reaches another machine as a device ([CLI](reference/cli.md)). |
| **Web app** | One app in TypeScript, with its network client compiled from Rust to WebAssembly. `dine app` serves it from the binary, or you host the files yourself. |
| **Desktop app** | The web app in its own window (Tauri), on Linux and Apple-silicon Macs. No server needed ([desktop.md](desktop.md)). |
| **iPhone app** | The web app in a native shell, with its key in the Keychain and push notifications ([ios.md](ios.md)). |
| **Sandbox** | A small Linux virtual machine per workspace (microsandbox), with its own kernel and disk. On Linux machines without KVM, a gVisor sandbox instead. The agent and its projects live here. |
| **dine-guest** | A small program `dined` copies into each sandbox. It keeps each agent's terminal running (so agents survive disconnects and `dined` restarts), lists open ports, and reports agent status. It holds no secrets and no authority. |
| **Control plane** | One machine of the fleet, the first by default. It holds the fleet's settings and secrets in one SQLite database, each secret sealed. The other machines are workers that ask it for what each sandbox needs ([control-plane.md](control-plane.md)). |
| **Relays** | Servers that forward encrypted packets between your screens and machines when no direct path exists. They cannot read them. By default the public n0 relays; or run the fleet's own ([relay.md](relay.md)). |

Every connection between screens and machines is QUIC through [iroh](https://www.iroh.computer/): both ends prove who they are by key, and traffic is end to end encrypted. A browser cannot send UDP, so the apps always go through a relay; machines connect directly when they can. No machine needs an open inbound port.

## Starting an agent from your phone

You tap **New agent** on your phone, pick a repository and type a prompt.

```mermaid
sequenceDiagram
  participant P as Phone app
  participant R as Relay
  participant W as dined (worker)
  participant C as Control plane
  participant S as Sandbox
  P->>R: "new" request, signed by the phone's key
  R->>W: forwards (cannot read it)
  W->>C: which credentials may this sandbox hold?
  C-->>W: checks the phone's signature, sends only those
  W->>S: boots a VM with placeholders, copies dine-guest in
  S->>S: clones the repository, starts the agent
  W-->>P: agent id
  P->>W: attach
  W-->>P: live terminal stream
```

1. The app sends one `new` request to the machine you chose, through the relay. The request is signed with the phone's own key.
2. `dined` checks that the key belongs to a device of the fleet and that devices may start agents.
3. If that machine is a worker, it asks the control plane for the credentials the new sandbox should get. The control plane checks the phone's signature before it hands over anything ([grant ledger](control-plane.md#the-grant-ledger)).
4. `dined` boots the sandbox with the network rules you chose and a placeholder for each credential, copies dine-guest in, and writes your agent profile (git identity, instructions, skills).
5. Inside the sandbox, git clones the repository and dine-guest starts the agent in a terminal it keeps.
6. The app attaches: `dined` pipes the terminal between dine-guest and your phone. Close the app and the agent keeps working; open it later and the terminal picks up where it is.

## An agent's request that needs a credential

The agent runs `gh pr create`, which calls GitHub with the token in `GH_TOKEN`.

```mermaid
sequenceDiagram
  participant A as Agent in sandbox
  participant X as Proxy on the host
  participant G as api.github.com
  A->>X: HTTPS request, Authorization: placeholder
  X->>X: is api.github.com granted for this credential?
  X->>G: same request, real token swapped in
  G-->>X: answer
  X-->>A: answer
```

1. The sandbox only ever had a placeholder in `GH_TOKEN`. The real token is on the control plane, and in the memory of the machine running this sandbox.
2. The request leaves the sandbox through a proxy on the host (microsandbox's TLS proxy, or one of dinery's own for clouds, Kubernetes, databases and SSH).
3. The proxy swaps the real token in only if the host is one the credential is granted for, and only in the header named for it.
4. Sent anywhere else, the placeholder stays a placeholder and the request is refused. A tricked agent can use the token against GitHub, but can never read it or send it elsewhere.

## Where to go next

- [Security model](security-model.md): what is trusted, where secrets live, how devices are allowed in.
- [Control plane](control-plane.md): which machine holds what, and what happens when it is down.
- [Recovery](recovery.md): what survives a crash.
- [Internals](internals.md): the protocols and mechanisms in full.
