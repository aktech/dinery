---
name: dine-preview
description: How your user sees a web server, dev server or page you run in this dine sandbox. Use whenever you start something on a port for the user to look at (a dev server, a docs site, an API they will call), so you tell them how to open it instead of giving a localhost address.
---

# Showing your user what you serve

You run inside a dine sandbox. Any server you start on a TCP port is listed in the dine app under your agent (Ports), with its page title, within seconds.

{{OPEN}}

- Start servers as you normally would. No `--host 0.0.0.0`, no `allowedHosts` or other host settings: the page reaches your server as `localhost:<port>`, so Vite, Next.js and others answer as they are. Hot reload and WebSockets work.
- When you start something for the user to see, tell them the port and how to open it (above). Never give a `localhost` address: it means nothing outside this sandbox.
- You cannot make a link that lets someone in: only the user's signed-in dine app can. Do not try to share pages any other way.
- A server must keep running for the page to load: start it in the background (or a terminal of its own) and leave it running.
