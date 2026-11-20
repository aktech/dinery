---
version: 1
slug: "web-src-resize-tsx"
primary_target: "web/src/resize.tsx"
related_targets: ["web/src/resize-view.ts","web/src/settings.tsx"]
---

# Surface: resizing a sandbox (agent screen More, Resize sheet; Resources in sandbox settings)

Mode: Operate. Audience: the solo developer giving an agent more room (a build is slow, a dev server ran out of memory) from a phone glance or a desk session, without overcommitting the machine and without losing the agent's work. Constraints: PRODUCT.md; DESIGN.md (Night Platform Rule on the agent screen, Seam Rule, Tabular Rule, 44px targets, reduced motion); the machine plans every move (ResizePlan), the panel never guesses.

States covered: loading, live change, restart change with why, next start (stopped), unchanged, CPUs shared with other sandboxes (warning), refusal (panel shows the machine's reason, Apply off), applying, restarting with the machine's progress, failed restart, a machine running an older dine (note instead of controls), gVisor (no disk size).

Rules this surface keeps: the footer line always says what Resize does (applies live, restarts once with the agents resuming, applies at next start, or the machine's refusal) before the button is pressed; sliders and chips cannot reach what is impossible (memory other sandboxes hold, memory in use when live, a smaller disk); a pending plan dims the footer line and Resize waits for the machine's answer.

## Direction contract

THESIS: A compact dialog that answers "how big, and what happens?" in one glance. Each size is one row: name, was → new, preset chips as the main way to pick, a plain slider for the steps between, and one line about the machine. The only marks on a track are memory in use (a tick) and where a change would restart the sandbox (a labelled band); the rest of the machine's room sits behind an info button.

OWN-WORLD: Ground tokens only, so settings sits on enamel and the agent screen on the night platform. Chips as everywhere else, pressed in ink; a 4px rail filled ink; an 18px ring thumb with corner-bracket focus; a 14px one-line footer summary with a small tone icon; Cancel and Resize right-aligned. DESIGN.md "Resize dialog" holds the measures.

STORY: The owner opens Resize, taps a preset (or drags, or uses arrow keys), reads "2 GB → 8 GB" and "Applies live" or "Restarts the sandbox once", then taps Resize; a live change closes the dialog with a toast, a restart shows its progress in the footer.

FIRST VIEWPORT: Agent screen, More, Resize: a popover under the bar on desks (420px), a bottom sheet on phones, titled "Resize sandbox" with "project · machine" and a close button; CPUs, Memory, Disk rows; the summary; Cancel and Resize. Settings: the same panel under Resources, with Reset in place of Cancel.

FORM: Extension of the settled transit wayfinding world, not a new form. seed:cbbba8465a0b5a52

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
