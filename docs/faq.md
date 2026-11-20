---
title: FAQ
weight: 2
description: Short answers to the questions people ask first.
---

# FAQ

## Does it need an account?

No. There is no dinery account and no sign-up. Your machines and devices know each other by keys they make themselves ([devices](concepts/devices.md)). The agents still need their own sign-in, such as a Claude or OpenAI key, which you store once with `dine cred add` ([agents.md](agents.md)).

## What does it run on?

`dined`, the part that runs agents, runs on Linux x86_64 and on Apple-silicon Macs (macOS 14 or newer). There is no build for Linux on ARM or for Intel Macs. You drive it from a browser, the desktop app (Linux and Mac) or the iPhone app. [install.md](install.md#requirements)

## Can I use it on Windows?

Not as a machine that runs agents: there is no Windows build of `dined`, and no Windows desktop app. A browser on Windows can still drive agents on your Linux or Mac machines, through the web app.

## Does it work without KVM?

Yes, on Linux machines without `/dev/kvm` (most cloud VMs) sandboxes run with gVisor instead of microVMs, and the installer must run as root. gVisor is a weaker boundary, and those machines refuse credentials, host folder mounts and per-host network rules for now. For agents that push code, use a machine with KVM. [internals.md](internals.md#linux-without-kvm-the-gvisor-backend)

## Which agents does it run?

Claude Code, Codex, Pi and Google Antigravity come in the sandbox image. Gemini CLI, opencode, aider, Cursor CLI, Amp, GitHub Copilot CLI, Qwen Code and Kimi Code are installed when first used. Any other command line works too: `dine new --agent "my-tool --flag"`. `dine presets` lists them. [agents.md](agents.md)

## What leaves my machine?

No usage data, ever. `dined` talks to relays and your other machines (end to end encrypted), and otherwise only to what you turn on: the browser's push service for notifications, GitHub for self-update, your mail server, and the services you connect. Your agents reach whatever their network rules allow. [security.md](security.md#no-telemetry)

## Do my keys and tokens go into the sandbox?

No. A sandbox only ever holds a placeholder. A proxy on the host puts the real value into requests to the hosts it is granted for, and nowhere else. An agent can use a granted token but cannot read it. [security model](security-model.md#where-secrets-live)

## Can an agent reach my home network or my machine?

Not by default. A sandbox cannot reach the host, your router, other machines on your network or the cloud metadata address. You can allow specific addresses (`dine new --allow 10.0.0.20`) or narrow the internet (`--net dev`). [security model](security-model.md#the-sandbox-is-the-boundary)

## Do I need to open a port or set up DNS?

No. Machines and devices connect out through relays, which forward packets they cannot read. You can run your own relay if you want no third party in the path. [relays](concepts/relays.md)

## Do agents keep running when I close the app?

Yes. The agent runs on the machine, not in the app. Close the app, lose signal, or restart `dined`, and it keeps working; open the app later and its terminal is where it is. The machine itself must stay on. [recovery.md](recovery.md)

## Can I use more than one machine?

Yes. Run `dine invite` on one machine and the `dine join` command it prints on the next. Every device then sees agents on every machine. [second-machine.md](second-machine.md)

## Can I use it from my phone?

Yes: in a browser on the same Wi-Fi (`dine lan-app on`), in a browser from anywhere when you host the app on HTTPS, or as the iPhone app you build with Xcode. There is no App Store or Play Store listing. [ios.md](ios.md)

## What if I lose my phone?

Run `dine revoke <key>` on any machine (`dine fleet` lists the keys). Every machine drops it within seconds, along with any device it let in. A device can never add machines or mount host folders, so a lost phone cannot widen its own reach. [security model](security-model.md#how-devices-are-allowed-in)

## Can several people share one fleet?

Yes, behind a sign-in proxy you run: each person signs in there, gets a role, and sees only the agents they started. [users.md](users.md)

## What does it cost?

dinery is free and open source under the Apache-2.0 license. You pay for your own machines and for the agents' model usage with their providers.
