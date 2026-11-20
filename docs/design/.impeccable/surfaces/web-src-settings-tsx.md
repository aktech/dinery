---
version: 1
slug: "web-src-settings-tsx"
primary_target: "web/src/settings.tsx"
related_targets: ["web/src/confirm.tsx","web/src/machine-error.ts"]
---

# Surface: sandbox settings (one sandbox's projects, extra agent, network rules, credentials, mounts, CPU and memory)

Mode: Operate. Audience: the solo developer changing a running sandbox, often from a phone while an agent waits on them. Job: change what the sandbox can reach and hold without losing the agents' work, and know whether each change restarts it. Constraints: PRODUCT.md and DESIGN.md (transit wayfinding, settled); the server refuses some changes for LAN-open and phone connections (mounting is owner-only, done with `dine mount` on the machine); CPU and memory are owned by the resize controls (web/src/resize.tsx), not by this brief's polish.

States covered: at rest; network rules, a mount and two projects; a Remove waiting for its second press; restarting (strip stays under the bar while scrolling); restart failed (danger notice with the machine's reason and what to do); a refused change (error in the section that sent it, in plain words); toast after a change. Demo: `?demo=agents&sandbox=rules|restarting|failed|refused`.

Unresolved: credentials cannot be deleted from the app (cred_remove exists in the protocol); "Another agent" duplicates the New agent flow; the global toast can cover the controls just used.

## Direction contract

THESIS: A sandbox's settings read like a station's service notice: each section says plainly what it controls and whether touching it stops the trains (restarts the sandbox). Refuses the category default, a flat preferences form where every switch looks equally harmless.

OWN-WORLD: The dine enamel ground and white plates with one-pixel seams; the agent's own stop on its machine line at the top; a 13px restart note with the refresh glyph under each heading; the accent-blue restart strip with light running along its edge; danger-soft notice for a failed restart; destructive actions fill danger on their second press.

STORY: The developer sees which agent and machine this sandbox belongs to, changes a rule or credential, sees that it restarts the sandbox, watches the restart strip, and if the machine refuses, reads why and what to do right where they acted.

FIRST VIEWPORT: Top bar with Back to Terminal and "Sandbox, projects on machine". The agent's stop on its coloured line. One lead sentence on restarts. The restart strip or failure notice when present. Then Projects ("No restart") with its rows and Add field. Below 900px headings stack over plates; from 900px a 200px heading column with the restart note beside the plates.

FORM: An extension of the settled transit wayfinding world, not a new form. seed:cbbba8465a0b5a52

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
