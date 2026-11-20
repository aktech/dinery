---
title: Quick start
weight: 2
description: One machine, Linux or Mac, from nothing to your first agent in minutes.
---

# Quick start: one machine

Everything here runs on one computer you own: a Linux box, a Linux laptop or an Apple-silicon Mac. You need no domain, no reverse proxy, no second machine and no account with the dinery project (there is none). You do need accounts for what the agent uses: GitHub for your repositories, and the agent's own provider (Anthropic for Claude Code, OpenAI for Codex, and so on).

## 0. What the computer needs

- **Linux on x86_64** with systemd, `curl` and `sha256sum`, and either:
  - **KVM** (most laptops, desktops and bare-metal servers): check with `ls -l /dev/kvm`. If you cannot read and write it, run `sudo usermod -aG kvm $USER`, then log out and in again. Install as your normal user.
  - **No KVM** (most cloud VMs): install as root. Sandboxes then run with gVisor, which cannot hold credentials yet, so step 4 does not work there. Use a machine with KVM for this guide.
- **Or an Apple-silicon Mac** (M1 or newer) on macOS 14 or newer.

Nothing needs a port opened: the computer connects out to [iroh's public relays](relay.md), and every device talks to it end to end encrypted.

## 1. Install

```sh
curl -fsSL https://dinery.aktech.app/install.sh | sh
```

It installs into your home directory only, starts `dined` (a systemd user service on Linux, a launchd agent on a Mac) and builds the sandbox image, which takes a few minutes the first time. When it is done:

```sh
export PATH="$HOME/.local/bin:$PATH"   # if `dine` is not found
dine doctor                            # dined answers, memory and disk are fine
```

[install.md](install.md) shows how to read and check the script before running it.

## 2. Open the app

Pick one; each is the same app.

- **A browser on this computer.** Run `dine app` and keep it running, then open <http://127.0.0.1:7433/>. Nothing else on your network can reach it.
- **The Mac app.** The `dine-<version>-arm64.dmg` of the [newest release](https://github.com/aktech/dinery/releases/latest): open it, drag **dine** to Applications, then Control-click it and choose Open the first time. It finds `dined` on this Mac by itself ([desktop.md](desktop.md)). The Linux desktop app is not in releases yet; on Linux use the browser.

## 3. Sign in

The app shows a code such as `BCDF-GHJK`. On the computer, run:

```sh
dine device approve BCDF-GHJK
```

using the code your screen shows. It prints the device's name, and the app moves on to your agents. Each browser or app signs in once. To sign out a device later: `dine fleet` lists them, `dine revoke <key>` removes one.

## 4. Add credentials

Agents never see your tokens: the sandbox holds a placeholder, which `dined` swaps for the real value only on requests to that service ([security.md](security.md)).

**GitHub.** Create a [fine-grained personal access token](https://github.com/settings/personal-access-tokens/new) for the repositories you want agents to work on, with **Contents: Read and write** and **Pull requests: Read and write**. Then:

```sh
dine cred add github      # paste the token when asked
```

**The agent's own sign-in.** For Claude Code, run `claude setup-token` on any computer where Claude Code is installed and signed in, then:

```sh
dine cred add claude      # paste the token it printed
```

`dine presets` lists the other agents and the credential each one takes. In the app, all of this is under Settings, Credentials.

## 5. Start an agent

```sh
dine new https://github.com/<you>/<repo> --agent claude --cred github --cred claude "explain this repo"
```

Use one of your own repositories, or `https://github.com/octocat/Hello-World` to try it. You are now in the agent's terminal; `Ctrl-]` detaches and the agent keeps running, also with your laptop lid closed if `dined` runs on another computer. In the app, **New agent** does the same, and every agent shows up with its terminal, its changes and what it needs from you. `dine ls` lists them in the terminal.

**Voice.** Dictation to an agent works with nothing installed in Chrome 139 or newer on a computer, which hears on the device. Safari, Firefox and the iPhone and Mac apps need a speech-to-text server: run any OpenAI-compatible one on your network (speaches, whisper.cpp's server) and give its address in Settings, Connectors, Speech ([voice.md](voice.md)).

## 6. Open a preview

When an agent starts a web server in its sandbox (ask it: "serve the site on port 8000"), open it:

- In the app: the agent's **Ports** panel, then **Open**.
- In the terminal: `dine open <agent-id>` (`dine ls` shows the id).

Either way it opens in this computer's browser on a `127.0.0.1` address of its own, a different origin from the app, so the previewed page cannot read the app's data. [previews.md](previews.md) has the details.

## 7. Use it from your phone

Your phone on the same Wi-Fi as the computer is enough; nothing to install on the phone.

```sh
dine lan-app on     # prints the address, for example http://10.0.0.20:7433/
```

In the app on the computer, open Profile, Devices, **Add a device**, choose **Browser**, and scan the QR code with the phone's camera. The phone opens the app and shows a code; the computer shows the phone and the same code. Check they match and **Approve**. Add the page to the phone's Home Screen. The page loads only while the phone is on that Wi-Fi (or the same tailnet); its traffic to the computer goes through the relay, end to end encrypted.

Know the trade-off: the page itself comes over plain HTTP on your Wi-Fi. Someone who can tamper with traffic on that network could serve the phone a different page, which would act with the phone's sign-in. Use it only on a network you trust (or over a tailnet, which encrypts it), and `dine lan-app off` when you no longer need it. Over plain HTTP the phone cannot send files, get push notifications or use the microphone; everything else works. [self-hosting.md](self-hosting.md#a-phone-on-the-same-wi-fi) has the details.

For the phone from anywhere, over HTTPS, either serve the app from any static HTTPS host you already have ([self-hosting.md](self-hosting.md), "Any static host over HTTPS"), or build the iPhone app on a Mac with Xcode ([ios.md](ios.md)).

## Add a second machine later

Install dinery on the other machine (step 1), then:

```sh
dine invite          # on this computer: prints a `dine join <token>` line, valid for 10 minutes
dine join <token>    # on the new machine
```

Signed-in devices see the new machine at once, with no new sign-in, and **New agent** lets you pick where each agent runs. The first machine keeps the credentials and sends each sandbox only what it was granted ([control-plane.md](control-plane.md)). [self-hosting.md](self-hosting.md) covers fleets, your own relay, previews on your own domain and backups; all of it is optional.

## If something fails

| What you see | What to do |
| --- | --- |
| `dine: command not found` | `export PATH="$HOME/.local/bin:$PATH"`, and add that line to your shell's profile. |
| `/dev/kvm is not usable` | `sudo usermod -aG kvm $USER`, log out and in, run the installer again. |
| `you can use /dev/kvm, but your systemd user manager ... cannot` | Your user's systemd, which runs dined, still has your groups from before you joined `kvm`. Reboot (or log out of every session), then run the installer again. |
| The app says it cannot reach the computer | Is `dined` running? `systemctl --user status dined` (Linux) or `dine doctor`. Does the computer reach the internet? |
| `no device is waiting with that code` | The code expired (10 minutes) or was mistyped: reload the app for a new one. |

More in [install.md](install.md#troubleshooting).
