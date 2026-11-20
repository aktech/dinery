---
title: Previews
weight: 8
description: "Open a web server an agent runs in its sandbox, in your own browser, without exposing it to anyone else."
---

# Previews

When an agent starts a web server in its sandbox (a dev server on port 3000, a docs site on 8000), you want to see it. The sandbox has no address anyone can reach, so dinery carries the page to you over the same encrypted connection as everything else. dinery lists each port an agent serves, with the page's title, under the agent's **Ports**.

## Ways to open one

- **On the computer running `dine app`:** tap **Open** in Ports. The page opens at a local address of its own, next to the app.
- **From a terminal:** `dine open <sandbox>` (the id `dine ls` shows) opens it in this computer's browser at a fresh `http://127.0.0.1:<port>/`.
- **From a phone or another computer on your network:** the desktop and iPhone apps open the machine's home-network link, which works while you are on the same Wi-Fi or tailnet.
- **From anywhere, over HTTPS:** give previews a domain of their own, and each port gets an address like `https://3000-k3x9ab2q.example-preview.net/`. This needs a DNS record and an HTTPS proxy you run.

## What keeps it safe

- **Its own origin.** A preview never shares an address with the app, so the page cannot read the app's storage or your sign-in.
- **Only you can open it.** Opening a preview needs a signed-in device. The link it makes is for one port only: a home-network or domain link works once, within 2 minutes, and sets a cookie for that one address; a grant in the app lasts 12 hours.
- **`dined` does not read the page.** Through the app and `dine open`, it passes the bytes between your browser and the sandbox without parsing them.

The home-network link is plain HTTP on your network: use it on a network you trust, or over a tailnet.

## Read more

- [Quick start, step 6](../quickstart.md#6-open-a-preview).
- [Previews](../previews.md): every way in detail, with the preview domain setup.
- [Self-hosting](../self-hosting.md#ports): the ports involved.
