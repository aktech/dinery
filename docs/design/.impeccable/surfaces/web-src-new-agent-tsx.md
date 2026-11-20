---
version: 1
slug: "web-src-new-agent-tsx"
primary_target: "web/src/new-agent.tsx"
related_targets: ["web/src/presets.ts","web/src/repos.ts","web/src/boot-steps.tsx"]
---

# Surface: New agent (start an agent, then follow its sandbox boot)

Mode: Operate. Audience: the solo developer starting an agent on one of their machines, one-handed on a phone or at a desk. Job: pick where, what code, which agent, what to do and what it may use, then start in one tap and watch the sandbox come up.

Constraints: PRODUCT.md and DESIGN.md; the transit world is settled (refinement inside it). Every product logo ships with the app. Amber stays reserved for needs you; risk and errors use danger. Light and dark; reduced motion; 44px targets.

States covered: filled form with several machines (fleet over a relay or LAN-open) and an offline one; one machine (no picker); machine picker with keyboard focus; machine slow to list its agents (dashed placeholder tiles); an older machine (three presets, no credentials); presets that cannot start (reason on the tile); agent installed on demand, with and without check warnings; agent without a prompt; Any command, empty and long; bad repository address with a one-tap https:// fix; Start off with its reason in the start bar; start refused by the machine (danger plate over Start); starting checklist, install step, failed boot with Change and try again.

Unresolved: whether a preset whose checks found risks should start with credentials off by default.

## Direction contract

THESIS: Starting an agent is adding a stop to a machine's line: the stop being built hangs from the chosen line and redraws as each choice is made. Refuses the category default of a modal wizard or a settings-style form with a submit button at the end.

OWN-WORLD: The incumbent enamel and night-platform world: ink sign plates, hairline chips that fill with ink when chosen, the server glyph on machine chips, dashed outlines for what is closed (an offline machine, a preset that cannot start), danger plates for refusals, corner-bracket focus, product logos on small white tiles.

STORY: The developer sees where the agent will run and what it will do before starting, starts it in one tap, and when something blocks or fails, reads what went wrong and what to do right beside Start.

FIRST VIEWPORT: Phone: top bar with back and "New agent"; the preview stop on the chosen machine's line; machine chips; repository field with recent chips; fixed start bar at the thumb with the reason Start is off or a refusal above it. Desktop: form in the left column (machine, repository, prompt, agent tiles, access), the preview stop sticky on the right, start bar along the bottom with summary, reason or error left of Start.

FORM: Extension of the settled transit wayfinding world (no new roll); seed reference of the incumbent world: seed:cbbba8465a0b5a52. Signature interaction: the preview stop redraws on its line with every choice; after Start it becomes the booting stop whose line fills with progress.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
