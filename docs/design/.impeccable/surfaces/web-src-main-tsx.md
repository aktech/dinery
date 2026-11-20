---
version: 1
slug: "web-src-main-tsx"
primary_target: "web/src/main.tsx"
related_targets: ["web/src/boot-steps.tsx","web/src/sign-in.tsx","web/src/ui.tsx"]
---

# Surface: the agent list and the app-wide states

Mode: Operate. Audience: a solo developer; phone glances ("does anything need me, did anything break, what is each agent doing") and desk sessions (walk the agents by keyboard, jump with the palette, start one). Constraints: PRODUCT.md; the dine mark and wordmark are binding; every asset ships with the app; standard web controls; light and dark; reduced motion; 44px targets.

Covers (main.tsx, with sign-in.tsx, boot-steps.tsx and ui.tsx): top bar, the Needs you board, the stopped-with-an-error plate below it, machine lines with agent stops, legend and route key, jump palette, notify offer, shortcuts strip. States: loading (lines drawn with blank stops), first run (one machine answers, nothing runs), unreachable machine with no agents (terminus "Cannot reach") and with last-seen agents (stops set back, no pulse, note says states are the last seen), every machine unreachable (lines, not the first-run screen), LAN-open over a WebSocket (the machine named by its address while connecting; out of reach, the note names the address every machine is reached through), sign-in by `dine device add`, could-not-start, the sandbox boot checklist and its failed, stopped and restarting plates. Demo scenarios: ?demo=agents|states|offline|empty|loading|lan|lan-offline|signin|broken.

Chosen direction: transit wayfinding, inherited from the app-wide brief; this surface is the map itself. Memorable moment: each machine a line, its agents stops, the working ones pulsing; what needs you on one amber board above.

Stopping, deleting and stopped agents show on their stops ("Stopping", "Deleting" with the dashed ring, "Stopped" with the idle ring); the controls live on the agent screen and in the jump palette (typed "stop" or "delete": danger items, armed with a danger wash on the first pick, a delete showing its unpushed-work warning), so a phone row stays one target with no destructive control beside it. Unresolved: acknowledging a failed agent (it can be opened or its sandbox deleted, not cleared from the board); sign-in has no hint when the machine never answers.

## Direction contract

THESIS: The fleet is a transit network: each machine a coloured line, each agent a stop with its live state, and the two things that need action (waiting, broken) lifted above the map. Refuses a grid of identical agent cards and a settings-style list.

OWN-WORLD: Enamel ground in light, night-platform ink in dark. Line colours from the mark in fleet order: amber, coral, signal blue, ink; grey dashed for a line out of reach. Ink sign plates for machine names, each carrying an outlined server glyph (no colour square). One signage sans (Fira Sans) with tabular figures; mono only for terminal lines. Pictograms: disc working, diamond needs you, ring idle, dashed ring starting, struck ring done, cross failed. One-device-pixel seams; 4px only for lines.

STORY: The developer sees at once what waits on them and what broke, what each working agent is doing and for how long, and which machine is out of reach and why; then opens one with a tap or starts a new one.

FIRST VIEWPORT: Top bar: mark, jump field, theme (an icon button showing the choice: half disc System, sun Light, moon Dark; a tap steps to the next and toasts it), profile, New agent as the one primary (bottom bar on a phone). Title "Agents" with pictogram counts and the route key. The amber Needs you board, then the white stopped-with-an-error plate, then machines as lines with stops: logo, prompt, elapsed right-aligned, state word and activity, repo. Out of reach: dashed grey line, outlined plate, terminus with "Cannot reach" and what to do.

FORM: Extension of the settled transit wayfinding world, no new roll; seed:cbbba8465a0b5a52 (position 4 of 7 on the original list). Raises kept: elapsed times right-aligned and tabular; marker size by urgency; only needs-you at full colour, failures loud only in their cross; hairline seams and control states as marks; destructive actions isolated by space. Signature interaction: a pulse runs down each working agent's segment (none on a line out of reach, static under reduced motion); a stop changing state plays its pictogram once.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
