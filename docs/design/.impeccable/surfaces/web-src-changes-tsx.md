---
version: 1
slug: "web-src-changes-tsx"
primary_target: "web/src/changes.tsx"
related_targets: ["web/src/changes.css","web/src/changes-view.ts"]
---

# Surface: Changes and the one-file diff

Mode: Operate. Audience: the solo developer checking what an agent changed in a sandbox, at a desk (review a diff file by file) or on a phone (is it pushed, does anything conflict). Constraints: PRODUCT.md and DESIGN.md; an extension of the settled transit world, no new tokens; read-only screen apart from copying a command; light and dark; reduced motion; 44px targets on phones.

States covered: loading, could not read (error), refresh failed with the last read kept (stale), no git projects, clean, pushed, behind, diverged, no upstream, not on a branch, many files grouped by folder and folded, every kind of change (modified, added, new, deleted, renamed, binary, conflict); diff with wrap on and off, conflict, binary, pure rename, deleted, cut at 256 KB (notice at top and end), diff error, keyboard focus on rows and the phone file picker.

Memorable moment: the branch drawn as the machine's line, with its commits as stops and the remote branch as a terminus.

Unresolved: whether Changes should offer one tap to ask the agent to resolve a conflict or push; whether unpushed work should reach the fleet's Needs you board.

## Direction contract

THESIS: What an agent changed is a stretch of its machine's line: the branch is a 4px line in the machine's colour, commits are stops, the remote branch is a terminus. Refuses the generic code-review screen of tinted pills and coloured letter badges.

OWN-WORLD: Enamel ground, white plates with one-pixel inset seams. Branch and remote names on ink sign plates; a detached head is a dashed outline like a closed line. Unpushed commits are filled ink stops, pushed ones rings, incoming a dashed grey segment. Amber only for conflicts, drawn with the needs diamond; M and R letters are ink badges; added green, deleted red. Live is the app's ink Live badge. Pressed fills ink, focus is corner brackets.

STORY: The developer sees whether the work is pushed and what to run next, spots any conflict first, opens a file and reads its diff, moving file to file with the keyboard or the thumb bar.

FIRST VIEWPORT: Top bar: back to Terminal, "Changes" with the Live badge, the machine's line badge and project names below, refresh at the right. Then the project name at 28px, its branch plate and upstream, the push status plate with its command well, then Uncommitted files as one plate of 48 to 56px rows.

FORM: Extension of the settled transit wayfinding world, not a new form. seed:cbbba8465a0b5a52

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
