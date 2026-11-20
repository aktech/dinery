# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

A solo developer who runs several coding agents at once on their own machines (one laptop or server is enough; more can join, such as cloud VMs). Two moments: short phone glances between other things ("does any agent need me? is it still working?"), and longer desk sessions in a desktop browser or the Linux desktop app, where they start agents, read terminals, review diffs and change sandboxes.

## Product Purpose

dine starts any coding agent in a sandbox in seconds, on any of the user's machines, and lets them control it from any screen. Success: one tap to a running agent, and at a glance the user knows which agents need them, which are working and what each is doing.

## Positioning

Lead: your machines, sandboxed. Every agent runs in its own microVM on hardware the user owns; real credentials never enter the sandbox. Also: any agent (Claude Code, Codex, Gemini, opencode, aider or any command, side by side) and any screen (one list of every agent on every machine, phone or desktop, no accounts, end to end encrypted).

## Operating Context

- Agents are long-running terminal sessions inside sandboxes; the app attaches to them over an encrypted link (iroh) or, in LAN-open mode, a WebSocket behind the user's own proxy.
- Agent statuses: starting, working, idle, needs input, exited, stopped (by the user), failed. Machines can be online or offline.
- Each agent card can carry a live activity line (the last line its terminal shows) and the time it entered its current status.
- Previews of ports served in the sandbox, a sandbox Chrome view, a Changes view (diffs, commits, push state), sandbox settings (network rules, credentials, mounts, CPU and memory), a profile synced to every agent (git identity, instruction files, skills, memory).
- Phone: iPhone home-screen web app, notifications when an agent needs input. Desktop: browser and a Tauri app.

## Capabilities and Constraints

- Terminology: agent, sandbox, machine, fleet, preview, profile, needs you.
- No telemetry, no third-party services at runtime: every asset (fonts, logos) ships with the app.
- Product logos (Claude, OpenAI Codex, Gemini, opencode, aider, GitHub) are shown as identification of the agent or repository, from pinned official sources listed in web/src/logos/SOURCES.md.
- Stop, start and delete: the agent screen's More menu stops the agent (it shows as stopped, not failed, and stays stopped across restarts), stops or starts its sandbox, and deletes the sandbox; stopping the agent and deleting ask twice, and an armed delete says how many unpushed commits and changed files it loses. Every device of the owner may, LAN-open included, since these only take access away. The agent list shows the result (Stopping, Stopped, Deleting); from the list, the jump palette (search button on a phone, Ctrl K on a desk) stops agents and deletes sandboxes when "stop" or "delete" is typed, with the same two presses and unpushed-work warning.

## Brand Commitments

- Name: dine, lowercase.
- The dinery logo is binding: the "Fleet" mark (a prompt chevron and a stack of three ember cursors) left of the "dinery" wordmark, as DESIGN.md (Brand) records. The rest of the visual system may be replaced.
- Voice: plain, short sentences, sentence case, says what happens. Errors say what went wrong and what to do.

## Evidence on Hand

- Real product: web/src (Preact), demo scenarios in web/src/demo.ts reachable with ?demo=agents|empty|states|offline|broken|signin|loading.
- No customers, testimonials or benchmarks exist; none may be invented.

## Product Principles

1. The agent's state comes first: what needs you, what is working, what it is doing right now.
2. One tap or one command for every flow.
3. Show that it is the user's own hardware and a sandbox, never a cloud service.
4. Calm at rest, alive when work happens.

## Accessibility & Inclusion

Phone-first touch targets, works in light and dark, respects reduced motion, readable at a glance outdoors on a phone.
