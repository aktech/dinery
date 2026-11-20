---
version: 1
slug: "web-src-profile-tsx"
primary_target: "web/src/profile.tsx"
related_targets: ["web/src/profile-files.ts"]
---

# Surface: profile (git identity, instruction files and their editor, skills, learned memory, other files, import from a machine)

Mode: Operate. Audience: the solo developer setting what every agent on every machine starts with. Job: read and change shared files and identity safely, knowing a change reaches every agent within seconds. Constraints: PRODUCT.md and DESIGN.md (transit wayfinding, settled); the profile is read from and written through any online machine; files are capped at 64 KB; there is no devices or machines management in the app (adding devices is owner-only, `dine device add` on a machine).

An On this device section closes the page in every state (also offline and loading): the theme as a three-way strip (System, Light, Dark; radios, the chosen part an ink plate), stored per device, never synced. States covered: at rest; full (project memory expanded, agents and commands files, overlong paths); a Remove waiting for its second press ("Remove everywhere?"); loading (says which machine it reads from) and connecting; no machine online (neutral notice); read error with Try again; editor; editor with unsaved text after Back (Back turns into "Discard changes" with a notice). Demo: `?demo=agents&profile=full|loading|error`, `&fleet=down`.

Unresolved: no list of which machines have received a change; no undo after a confirmed delete.

## Direction contract

THESIS: The profile is the fleet's shared timetable: one set of instructions every agent on every line follows, so every change and every deletion is shown as reaching everyone. Refuses the category default, an account settings page about a person.

OWN-WORLD: Enamel ground, white plates with one-pixel row seams, file rows with mono paths and tabular sizes, ink identity tile, the learn-risk line as ink-2 text with the alert glyph (amber stays reserved for needs you), danger fills only on a delete's second press, neutral platform-grey notices for offline and unsaved text.

STORY: The developer checks who agents commit as, opens an agent's instruction file, edits and saves it, removes a stale skill after confirming it leaves every agent, and decides whether agents may share what they learn knowing the risk.

FIRST VIEWPORT: Top bar with Back to Agents and "Profile, every agent, every machine". One lead sentence. Git identity plate: identity tile with name and email, Name and Email fields, Save at the right. Then Instructions and memory rows (agent, path, size or "Not set", chevron). From 900px a 200px heading column beside the plates.

FORM: An extension of the settled transit wayfinding world, not a new form. seed:cbbba8465a0b5a52

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
