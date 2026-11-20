---
version: 1
slug: "web-src-terminal-tsx"
primary_target: "web/src/terminal.tsx"
related_targets: ["web/src/ports-view.tsx","web/src/ports.ts","web/src/browser/view.tsx"]
---

# Surface: the agent screen (terminal, desk dock, phone port rail and sheet, sandbox browser view)

Mode: Operate. Audience: the solo developer watching one agent: a phone glance (is it working, does it need me, open the page it serves) or a desk session (read the terminal, watch the sandbox's Chrome, open ports). Constraints: PRODUCT.md; DESIGN.md's Night Platform Rule (term palette in both themes); every pressable target 44px on touch; reduced motion; no third-party assets.

States covered: running terminal, needs input, starting (boot steps), sandbox failed (with Sandbox settings and All agents), connecting, agent finished (exit 0), agent exited with an error, link dropped (Reconnect re-attaches in place), More menu (popover on desk, sheet on phone) with Stop agent, Stop or Start sandbox and Delete sandbox past a seam: stop agent and delete arm on the first press (danger wash, filled icon), an armed delete says how much unpushed work it loses (danger text) or that it could not check, the action in flight shows a spinner and "Stopping" in the bar, every item disabled with the reason when the machine is out of reach. Agent stopped (stop icon, "The agent was stopped"), sandbox stopped (Start sandbox), sandbox failed (Start again first), failure to stop (danger toast), deleted (back to the list with a toast). Desk dock: live Chrome card, Chrome off (compact row), ports with new and closed flags, a port that is not a web page (command well), a port that did not open, no ports, LAN note. Phone: port rail (scroll with edge fade), empty rail, rail open failure shown inline under the rail, LAN note, ports sheet. Browser view: live, connecting, connection closed, off, page jumps.

Rules this surface keeps: terminal keys show only while a live terminal can take them; a dead end always offers a next step; Chrome off never outweighs the ports; nothing floats over the agent's question on a phone.

Unresolved: keyboard shortcuts on this screen (Esc belongs to the terminal); a resize entry point (CPU, memory, disk) joins the dock or More menu from a separate component.

## Direction contract

THESIS: The agent screen is the night platform at one stop: the terminal is the track, the machine's line runs under the bar, and everything the sandbox serves is signed like platform numbers. Refuses the category default, a terminal wrapped in a toolbar of unlabeled icons and modal dialogs.

OWN-WORLD: Term family grounds (term, term-2, term-3), term-seam hairlines, the machine's line colour as a 4px stroke under the bar with a pulse while working, ink port plates with white numbers, a Live badge with an ok dot, dashed frames and hollow terminus rings for absence, corner-bracket focus, filled term-ink for pressed.

STORY: The developer sees the agent's state in the bar, reads the terminal, and opens any page the sandbox serves in one tap; when the agent stops or the link drops, the screen says what happened and offers the next step.

FIRST VIEWPORT: Bar with back, agent name, status pill, machine line badge and agent kind, then the line stroke. Desk: terminal left, dock right (Browser card, then Ports rows). Phone: rail of port cards with an all-ports button, terminal, keys bar at the bottom.

FORM: Extension of the settled transit wayfinding world, not a new form. seed:cbbba8465a0b5a52

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
