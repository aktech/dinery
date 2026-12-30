---
name: dine
description: Every coding agent on your own machines, drawn as a transit network.
colors:
  amber: "#ffb547"
  coral: "#ff6f61"
  signal-blue: "#3d63dd"
  brand-ink: "#14181d"
  canvas: "#f6f7f5"
  surface: "#ffffff"
  surface-2: "#eef0ec"
  surface-3: "#e2e5e0"
  line: "#d3d8d1"
  line-strong: "#aeb5ad"
  ink: "#1d2133"
  ink-2: "#363b4e"
  ink-3: "#50566a"
  ink-4: "#646a7d"
  route-off: "#a3a9a2"
  accent-text: "#2d4fc0"
  accent-soft: "#e5ebfb"
  action-hover: "#2b313a"
  needs: "#8a5100"
  needs-soft: "#fff1d6"
  on-board: "#1d1405"
  on-board-2: "#4a3612"
  danger: "#bf2f27"
  danger-mark: "#e0463c"
  danger-soft: "#fdebe8"
  ok: "#1a7a4f"
  ok-soft: "#e1f2e9"
  term: "#0d1013"
  term-ink: "#e9ecee"
  term-2: "#161a1f"
  term-3: "#20252b"
  term-line: "#2b3138"
  term-ink-2: "#aab1b9"
  term-ink-3: "#7d858f"
typography:
  display:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "32px"
    fontWeight: 600
    lineHeight: "38px"
    letterSpacing: "-0.02em"
    fontFeature: "\"tnum\" 1"
  headline:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "28px"
    fontWeight: 600
    lineHeight: "34px"
    letterSpacing: "-0.02em"
  title:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "17px"
    fontWeight: 600
    lineHeight: "24px"
  body-strong:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: "22px"
  body:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: "22px"
    fontFeature: "\"tnum\" 1"
  label:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "18px"
  badge:
    fontFamily: "Fira Sans, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "16px"
  mono:
    fontFamily: "Cascadia Code, ui-monospace, Menlo, monospace"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "19px"
rounded:
  badge: "6px"
  control: "8px"
  panel: "12px"
  plate: "12px"
  sheet: "16px"
  pill: "999px"
spacing:
  s1: "4px"
  s2: "8px"
  s3: "12px"
  s4: "16px"
  s5: "20px"
  s6: "24px"
  s8: "32px"
  s10: "40px"
  s12: "48px"
  tap: "44px"
  gutter: "16px"
  gutter-wide: "32px"
  bar: "56px"
  rail: "40px"
  stroke: "4px"
components:
  button-primary:
    backgroundColor: "{colors.brand-ink}"
    textColor: "{colors.surface}"
    typography: "{typography.body-strong}"
    rounded: "{rounded.control}"
    padding: "0 16px"
    height: "44px"
  button-primary-hover:
    backgroundColor: "{colors.action-hover}"
  button-secondary:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0 16px"
    height: "44px"
  button-secondary-pressed:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.canvas}"
  button-large:
    padding: "0 20px"
    height: "52px"
  icon-button:
    textColor: "{colors.ink-2}"
    rounded: "{rounded.control}"
    size: "44px"
  input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "10px 12px 8px"
    height: "44px"
  chip:
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "40px"
  chip-pressed:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.canvas}"
  dropdown:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "6px 10px 6px 12px"
    height: "44px"
  dropdown-list:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "4px"
  dropdown-option-active:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    height: "40px"
  segmented:
    backgroundColor: "#eceef2"
    textColor: "{colors.ink-3}"
    rounded: "{rounded.control}"
    padding: "2px"
    height: "32px"
  segmented-chosen:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "5px"
    height: "26px"
  switch:
    backgroundColor: "{colors.line-strong}"
    rounded: "{rounded.pill}"
    size: "44px x 24px"
  switch-on:
    backgroundColor: "{colors.ink}"
  line-badge:
    backgroundColor: "{colors.brand-ink}"
    textColor: "{colors.surface}"
    typography: "{typography.badge}"
    rounded: "{rounded.badge}"
    padding: "1px 8px 0 4px"
    height: "24px"
  line-plate:
    backgroundColor: "{colors.brand-ink}"
    textColor: "{colors.surface}"
    rounded: "{rounded.badge}"
    padding: "0 12px 0 6px"
    height: "38px"
  needs-board:
    backgroundColor: "{colors.amber}"
    textColor: "{colors.on-board}"
    rounded: "{rounded.plate}"
    padding: "4px"
  status-pill:
    backgroundColor: "{colors.surface-2}"
    textColor: "{colors.ink}"
    typography: "{typography.badge}"
    rounded: "{rounded.badge}"
    padding: "2px 8px 0 6px"
    height: "24px"
  status-pill-needs:
    backgroundColor: "{colors.amber}"
    textColor: "{colors.on-board}"
  port-plate:
    backgroundColor: "{colors.brand-ink}"
    textColor: "{colors.surface}"
    typography: "{typography.badge}"
    rounded: "{rounded.badge}"
    padding: "2px 7px 0"
    height: "22px"
  live-badge:
    backgroundColor: "{colors.brand-ink}"
    textColor: "{colors.surface}"
    typography: "{typography.badge}"
    rounded: "{rounded.badge}"
    padding: "2px 7px 0 6px"
    height: "22px"
  port-row:
    textColor: "{colors.term-ink}"
    rounded: "{rounded.control}"
    padding: "8px"
    height: "44px"
  port-row-action:
    textColor: "{colors.term-ink-3}"
    rounded: "{rounded.control}"
    size: "44px"
  port-row-pressed:
    backgroundColor: "{colors.term-ink}"
    textColor: "{colors.term}"
  port-flag-new:
    backgroundColor: "{colors.term-ink}"
    textColor: "{colors.term}"
    typography: "{typography.badge}"
    rounded: "{rounded.badge}"
    padding: "2px 6px 0"
    height: "20px"
  rail-port:
    textColor: "{colors.term-ink}"
    rounded: "{rounded.control}"
    padding: "5px 8px 4px"
    height: "48px"
  dock:
    backgroundColor: "{colors.term-2}"
    padding: "16px"
  port-sheet:
    backgroundColor: "{colors.term-3}"
    textColor: "{colors.term-ink}"
    rounded: "{rounded.sheet}"
    padding: "8px 8px 0"
  preset-choice:
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "8px 34px 8px 12px"
    height: "60px"
  preset-choice-pressed:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.canvas}"
  sign-plate:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    rounded: "{rounded.sheet}"
    padding: "40px 24px 24px"
---

# Design System: dine

## Overview

**Creative North Star: "The Network Map"**

The fleet is a transit network. Each machine is a coloured line, each agent a stop hanging from it, and each stop carries its live state as a pictogram. The world is enamel wayfinding signage: a white enamel ground in light, a night-platform ink ground in dark, ink sign plates for names, heavy 4px line strokes, and one-device-pixel seams for everything else. It refuses the category default of a grid of identical cards or a settings-style list.

Density is signage density: one sans with tabular figures, big state, short words, generous separation between lines. The page is calm at rest. Only two things are loud: the amber "Needs you" board and the pulse travelling down a working agent's segment. Everything else is restrained ink on enamel, so urgency is never diluted.

Light and dark are both first class; the line colours stay fixed across themes, while grounds, ink and the signal-blue line are re-tuned for the night platform.

**Key Characteristics:**
- Machines as vertical lines in fleet order (amber, coral, signal blue, ink), agents as stops.
- A static status mark system in one circle family, sized by urgency.
- Ink sign plates and badges carry machine names; the line colour rides on them as a swatch.
- Hairline seams (1px, 0.5px on 2x screens) everywhere except the 4px line stroke.
- Tabular figures for every number and time; elapsed times right-aligned tight to the row edge.
- Control states drawn as marks: hairline at rest, filled ink when pressed, corner brackets for focus.

## Brand

The logo is the mark, "Fleet", left of the "dinery" wordmark: one lockup wherever the name appears. No page shows the wordmark alone.

- **Mark:** a prompt chevron (you, giving one instruction) and a stack of three cursor blocks: the agent here in front, the same agent on your other machines fading behind it. Source: `web/src/brand-mark.ts`, exact geometry on a 100 unit canvas (chevron (14,40) (32,58) (14,76) at stroke 12 with round ends; cursors 22 by 44, radius 4, the front one at (52,36), each further one 9 up and 9 right, 3 units apart).
- **Colours:** ground #0B0B0C (near black: the icon tile); cursors Ink blue #1D3A6B at 100%, 55% and 28% on light grounds, and the light Ink blue #8FB3E8 at 100%, 60% and 30% on dark grounds and the icon tile; chevron #FFFFFF on dark grounds and #0B0B0C on light ones, and the wordmark takes the chevron's colour (`--logo-ink`). They are fixed, and separate from the interface's line colours below. The 16 and 32 px favicons are hinted to whole pixels and fade the cursors less (72%, 46%) so the stack still reads.
- **Wordmark:** "dinery" in Be Vietnam Pro Bold, outlined in `web/src/brand-glyphs.ts`.
- **Lockup:** the stack spans the d (its top level with the d's top, the front cursor's foot on the baseline), and one cursor width separates mark and word. In the app it is `Logo` (`web/src/ui.tsx`); the app icon alone is `Mark`. As files: `dine-logo.svg` (light grounds) and `dine-logo-white.svg` (dark grounds).
- **Files:** `web/tests/brand.mjs` writes every SVG in `web/public/brand`, and `scripts/brand-pngs.py` renders the PNGs from them; `scripts/ios-assets.py` makes the iPhone icon and `scripts/macos-icon.py` the Mac icon from `app-icon.svg`. The landing page and docs site use these files, not copies. Regenerate everything with `node web/tests/brand.mjs web/public && python3 -I scripts/ios-assets.py`.

## Colors

Three line colours plus ink, on a cool enamel neutral ramp; colour means a line or a state, never decoration.

### Primary
- **Mark Amber** (amber): line 0, the "Needs you" board, the needs-you disc. The loudest colour in the system and reserved for "this needs you".
- **Mark Coral** (coral): line 1, the failed toast icon.
- **Signal Blue** (signal-blue): line 2, focus brackets, caret and the accent family (accent-text for links, accent-soft for tinted rows). In dark it lifts to #6f8dff for the line and #7d98ff / #a3b6ff for accent and focus.
- **Brand Ink** (brand-ink): line 3, every sign plate and line badge in both themes, the primary action in light.

### Neutral
- **Enamel Ground** (canvas): page ground; dark #0d1013.
- **Plate White** (surface), **Platform Grey** (surface-2), **Worn Grey** (surface-3): plates, hover fills, skeletons and switch tracks; dark #161a1f / #1d2228 / #262c33.
- **Seam** (line) and **Strong Seam** (line-strong): hairline dividers and control outlines respectively; dark #2c333a / #47505a.
- **Ink ramp** (ink, ink-2, ink-3, ink-4): primary text, secondary text, meta and quiet state, placeholders. Dark #eef0f5 / #c9cdd8 / #a3a9b8 / #8f95a6. Primary reads at 12:1 or more, secondary at 9:1, and each quieter step is clearly dimmer than the one above (contrast.test.ts). The sidebar has its own three: rows near-white in dark (#ebecef on #1b1d22) and near-black in light, section labels (Hosts, Schedules) a dim grey in sentence case.
- **Closed Line Grey** (route-off): an unreachable machine's dashed line and outlined plate.
- **Terminal Night** (term, term-2, term-3, term-line, term-ink, term-ink-2, term-ink-3): the agent screen in both themes. term is the terminal and code wells, term-2 the dock, rail and bars, term-3 the phone sheet and counts, term-line its seams; the term-ink ramp is its text, from title to quiet meta and icons.

### State
- **Needs** (needs, needs-soft): needs-you text and tinted rows; dark #ffc56f / #2b2010. On the amber board text uses on-board and on-board-2, never grey.
- **Danger** (danger, danger-mark, danger-soft): failed text, the failed cross, destructive buttons; dark #ff8d82 / #ff6f61 / #2d1714.
- **OK** (ok, ok-soft): online link state, allowed hosts, added diff lines; dark #63d39d / #12271d.

### Named Rules
**The Line Order Rule.** Machines take line colours in fleet order: amber, coral, signal blue, ink. A machine's colour is its identity everywhere it appears (line, plate swatch, badge swatch, route key).

**The One Loud Board Rule.** Only needs-you content appears at full colour. Working, idle and exited agents stay in ink and grey; amber at scale means "needs you" and nothing else.

**The Night Platform Rule.** The agent screen is always the night platform: it re-maps canvas, ink, surface and line to the term family in both themes, so the dock, rail and sheet are dark even in a light app.

**The Fixed Mark Rule.** amber, coral, signal-blue and brand-ink are the line colours and do not change between themes; plates and badges stay brand-ink on the dark ground too.

## Typography

**Display Font:** Fira Sans (self-hosted, 400 / 600 only; with -apple-system, Segoe UI, sans-serif)
**Body Font:** Fira Sans
**Label/Mono Font:** Fira Code for code in the UI; Cascadia Code for the terminal by default, whose box drawing is tuned to its cells. Each person may pick another terminal font (Fira Code, JetBrains Mono, Source Code Pro, IBM Plex Mono or the system monospace), size, line height and ligatures in Settings > Appearance; the size snaps to whole-pixel cells

**Character:** Fira Sans is a humanist sans: open, plain, legible small. Mono appears only where the content is literally code or terminal output.

### Scale
Every size and weight in the stylesheets is a token on `:root` (`web/src/typography.test.ts` fails on any other value).

- **Weights:** `--weight-regular` 400 for everything but headings: body, values, list rows, labels, buttons, badges and emphasis (`b`, `strong`), so nothing reads as bold; `--weight-semibold` 600 for headings and titles only. No 700 file ships, and `font-synthesis-weight: none` stops the browser drawing a fake bold.
- **Sizes:** `--fs-2xs` 12, `--fs-xs` 13, `--fs-sm` 14, `--fs-md` 15 (body), `--fs-input` 16 (fields, so phones never zoom), `--fs-lg` 17, `--fs-xl` 20, `--fs-2xl` 28, `--fs-3xl` 32, `--fs-4xl` 44 (the empty-state hero).

### Hierarchy
- **Display** (600, 32px, -0.02em): page titles and the start-up error heading.
- **Headline** (600, 28px, -0.02em): the heading on sign plates (sign-in, could not start).
- **Title** (600, 17px): top bar title, section and group headings, a machine's name on its plate.
- **Body** (400, 15px): running text, list rows, values; fields use 16px.
- **Label** (400, 13px): field labels, link state, legends, stop state lines, a stop's prompt.
- **Badge** (400, 12px): line badges, status pills, port chips, the Live badge, New and Closed flags.
- **Mono** (400, 12px to 14px): activity lines and code.
- **Selected** options and rows show a check or a background, never a heavier weight.

### Named Rules
**The Line Order Rule.** Machines take line colours in fleet order: amber, coral, signal blue, ink. A machine's colour is its identity everywhere it appears (line, plate swatch, badge swatch, route key).

**The One Loud Board Rule.** Only needs-you content appears at full colour. Working, idle and exited agents stay in ink and grey; amber at scale means "needs you" and nothing else.

**The Night Platform Rule.** The agent screen is always the night platform: it re-maps canvas, ink, surface and line to the term family in both themes, so the dock, rail and sheet are dark even in a light app.

**The Fixed Mark Rule.** amber, coral, signal-blue and brand-ink are the line colours and do not change between themes; plates and badges stay brand-ink on the dark ground too.

## Typography

**Display Font:** Overpass (self-hosted, 400 / 600 / 700; with -apple-system, Segoe UI, sans-serif)
**Body Font:** Overpass
**Label/Mono Font:** Cascadia Code (with ui-monospace, Menlo), for prompts typed as commands, activity lines, terminal and diffs only

**Character:** Overpass is a highway-signage sans: open, plain, legible at a glance outdoors. Cascadia is the terminal's voice and appears only where the content is literally code or terminal output.

### Hierarchy
- **Display** (700, 32px / 38px, -0.02em): page titles and the start-up error heading.
- **Headline** (700, 28px / 34px, -0.02em): the heading on sign plates (sign-in, could not start).
- **Line plate name** (700, 18px / 24px): a machine's name on its ink plate.
- **Title** (700, 17px / 24px): top bar title, board heading, a needs-you row's prompt. Board elapsed time steps up to 20px / 26px.
- **Body strong** (700, 15px / 22px): a stop's prompt, clamped to two lines.
- **Body** (400, 15px / 22px): running text; fields use 16px so phones never zoom.
- **Label** (700, 13px / 18px): field labels, link state, legends, stop state lines, dock headings. Port kinds, rail titles and page jumps use 600 at 12 to 13px.
- **Badge** (700, 12px / 16px): line badges, status pills, port chips, port plates, the Live badge, New and Closed flags.
- **Mono** (400 to 600, 12.5px to 14px): activity lines and code.

### Named Rules
**The Tabular Rule.** Every number and time uses tabular figures (`tnum` on body and on every control). Elapsed times are right-aligned and never wrap.

**The Weight Rule.** Hierarchy comes from size and the three weights, not from tracking. No positive letter-spacing and no uppercase labels.

## Layout

A single centred column: 880px for detail screens, 1240px for the agent list, with a 16px gutter on phones and 32px from 720px up, plus safe-area insets on every edge. Spacing sits on a 4px grid (4, 8, 12, 16, 20, 24, 32, 40, 48). The sticky 56px top bar sits on the ground and gains a one-seam rule only once scrolled.

The agent list is the map: a page title with the pictogram legend and route key, the amber board, then machines in a grid of `repeat(auto-fill, minmax(min(100%, 460px), 1fr))` with 40px row and 48px column gaps. Each stop is a two-column grid: a 40px rail column holding the 4px line and the marker at 23px from the top, then the stop body.

The agent screen splits at 1040px. From 1040px up a dock sits beside the terminal, 420px wide by default, with 24px between its sections (Browser, then Ports). It opens and closes from one bar toggle (Ctrl or Cmd+.) that remembers the choice per device; when open, an X at the end of its tab bar closes it too. Its left edge is a drag handle (300px up to 60% of the window, arrows nudge, double-click resets) whose width is remembered per device. Below 1040px the dock becomes a rail of port cards between the bar and the terminal, and a button at the rail's end opens everything in a bottom sheet; rows there grow to 48px.

Breakpoints are 480, 560, 720, 900 and 1040px. Below 720px the route key hides (plates already name each machine), legend words collapse to pictograms, and the main action moves into a fixed bottom action bar where the thumb is. Every pressable target is at least 44px.

## Elevation & Depth

Flat by default. Depth is tonal: enamel ground, white plates, and hairline inset seams (`inset 0 0 0 var(--seam)`) instead of borders or shadows. Shadows exist only for things that float above the map.

### Shadow Vocabulary
- **Float** (`box-shadow: 0 4px 10px rgb(20 24 29 / 0.08), 0 28px 60px -20px rgb(20 24 29 / 0.38)`): command palette, toasts, diff overlays.
- **Lift** (`box-shadow: 0 2px 4px rgb(20 24 29 / 0.05), 0 12px 28px -12px rgb(20 24 29 / 0.28)`): small raised panels in Changes.
- **Menu** (`box-shadow: inset 0 0 0 var(--seam) #3a424b, 0 24px 60px -12px rgb(0 0 0 / 0.7)`): the dark menu, its phone sheet and the ports sheet.

### Named Rules
**The Seam Rule.** A divider or outline is one device pixel (1px, 0.5px at 2dppx). The only heavy stroke is the 4px line.

**The Float-Only Shadow Rule.** Nothing on the map casts a shadow. Only overlays (palette, menu, toast) float.

## Shapes

Rounded sign plates, never pills for containers: 6px for badges and line plates, 8px for controls, 12px for panels and the board, 16px for sign plates and the phone sheet. Line swatches are small rounded squares (4px to 5px radius). Lines are straight 4px vertical strokes that end at the last stop; an unreachable or connecting machine draws a dashed line (7px on, 6px off). A terminus is a hollow 16px ring. Status is one static circle family on a 16 unit grid (candidates compared in docs/notes/state-marks.html). Nothing loops: a mark that keeps moving reads as "taking forever".

- **Needs you:** amber disc with a "!" (needs-mark-ink), the largest marker (16px in lists, 24px on a line).
- **Working:** ring with its right half filled, in ok green.
- **Idle:** hollow ring.
- **Starting:** dashed ring.
- **Stopped (exited):** grey disc with a stop square cut out.
- **Failed:** danger-mark disc with a cross cut out.

The sign-in plate carries the plate rule: three 4px bands of amber, coral and signal blue along the top edge.

Empty and closed states borrow the line's geometry: no ports is a hollow terminus ring inside a dashed plate (1.5px), a browser that is off is a dashed picture frame, and a closed port strikes through its plate number.

## Components

### Buttons
Hairline sign plates that fill with ink when pressed.
- **Shape:** gently rounded (8px), 44px tall, 52px for the large variant.
- **Primary:** brand-ink plate with white text in light; in dark it inverts to light ink (#eef0f1) with dark text. One primary per screen ("New agent" on the list).
- **Secondary:** transparent with a strong-seam hairline; hover fills platform grey and darkens the outline; pressed fills ink with ground text.
- **Quiet:** no outline until hovered. **Danger:** danger text, fills danger when pressed, kept apart from other actions by empty space.
- **Focus:** four corner brackets 5px outside the control in signal blue (2px), drawn with a conic mask; never a full ring.

### Chips
- **Style:** 40px, 8px radius, strong-seam hairline, 14px semibold.
- **State:** pressed fills ink. Allowed hosts take ok text, blocked hosts danger text. Choosing one machine, size or agent is a segmented control, not chips.

### Cards / Containers
There are no agent cards. Containers are plates:
- **Toggle group and panels:** white plate, 12px, inset seam, rows split by a one-seam rule; rows are 60px with a switch on the right.
- **Sign plate:** white, 16px radius, 40px top padding below the three-colour plate rule, max 460px wide.
- **Choices (New agent):** one tile per agent preset (60px, `repeat(auto-fill, minmax(196px, 1fr))`, two a row below 480px): the product logo on its small tile, the name in bold, the maker at 13px. Chosen fills ink with a check that scales in at the right; a preset that cannot start draws a dashed outline with a dimmed logo.
- **Folded sections (New agent, schedule form):** the repository, prompt and agent stay open; Machine, Access, Network, Sandbox and a custom agent's Settings fold to one row: icon, name, `·`, the current value in ink-3, a chevron that turns 90° open. The whole row is a button with `aria-expanded`; on a phone the value wraps under the name. A row opens by itself, tinted `--needs-soft` with an alert line, when something in it needs attention (the picked machine is offline, the agent's own sign-in is not stored, a given credential was refused, a custom agent needs setup or reads untrusted content with too much reach). Rows left open stay open on that browser.
- **Install note:** a white panel (12px, inset seam, 14px / 21px ink-2 text) before Start, with a download icon, or an alert icon when the checks found a problem, saying the agent is installed in its sandbox on first start.

### Inputs / Fields
- **Style:** white field, 8px radius, strong-seam hairline, 44px, 16px text, ink-4 placeholder; labels are 13px bold ink-2 above.
- **Focus:** the hairline turns ink and signal-blue corner brackets are drawn 5px outside as a border image.
- **Error:** danger text below the field with what went wrong and what to do.

### Dropdowns (combobox.tsx)
The one way to pick from a list; there are no native `<select>`s.
- **Button:** a field (44px, 8px radius, strong-seam hairline) showing the chosen option and an up-down chevron at the right. It names only the label; a `rich` one runs the option's second line after it, cut short.
- **List:** beside the button, a white plate (12px radius, strong seam, Float shadow) at least 280px wide and at most 360px tall, below the button or above it when only above has room. A search field (16px, search icon) sits at the top for lists of seven or more and takes focus; it matches every word against the label, short id, second line and group heading, loosely as letters in order, closest first. A shorter list takes the keyboard itself and jumps to the label starting with the letters typed.
- **Rows:** 40px; a status pictogram, the label in semibold, a short id in a mono tag, a 13px ink-3 second line, meta (such as "2h ago") right-aligned in 12px tabular figures, and a check on the chosen one. The highlighted row fills platform grey with a seam. Groups (a machine, a folder) take a 12px semibold ink-3 heading and a seam between them. Nothing found reads "No results".
- **Keys:** arrows (wrapping, skipping disabled rows), Home, End, Enter picks, Escape and Tab close, and focus returns to the button. While a dropdown has the keyboard, the screen's shortcuts stand aside.
- **Phone (below 720px):** the list opens as a bottom sheet (16px radius, grab bar, title and close), search on top without raising the keyboard until tapped, 52px rows with the second line on up to two lines.
- **Workspace and agent pickers:** the project with the workspace's short id, grouped by machine; the second line is the agent's first prompt line and its state (and how many agents a workspace holds); meta is the last activity.

### Segmented control (segmented.tsx)
The one control for one choice of a few, shaped like shadcn's Tabs: What runs, When, Network, Security, Machine, Sends from, the resize presets, Theme, the list filter. A choice that changes the form below stays a segmented control; a plain yes/no is a switch.
- **Track:** 32px tall, as wide as its words (`fill` only where a use needs the full row), 8px radius, 2px inset, a muted ground (`--seg-track`) with a 1px edge (`--seg-edge`). Too wide for the screen, it scrolls sideways and fades at the edge with more; it never squashes or wraps, and the chosen segment is scrolled into view.
- **Segments:** 26px, 10px sides, 14px regular, an optional 15px leading icon. The others are ink-3, ink on hover; one that cannot be chosen (an offline machine) is half-faded and still heard.
- **Chosen:** a raised plate in the card colour (`--seg-plate`: white in light, #262b36 in dark) with a hairline and a soft 1 to 3px shadow, under ink text; never an accent fill. It slides to a new choice in 220ms, and jumps under reduced motion.
- **Keys:** a radio group with one tab stop; arrows (skipping what cannot be chosen) and Home/End move and choose. Focus is a 2px focus-colour ring inside the segment, so a scrolling track never clips it.
- **Toggle group:** several on/off choices at once (days of the week, a notice's channels) on the same track; each one that is on sits on its own plate. Each is its own tab stop.

### Switches and toggles
- **Switch:** a 44 by 24px pill, Strong Seam when off and ink when on, with a 20px round thumb (white in light, ink-2 when off in dark, ground colour when on) that slides 20px. Keyboard focus draws the corner brackets around its whole row.
- **Toggle buttons (days of the week, notification channels):** the segmented control's toggle group.

### Navigation
- **Top bar:** the logo (mark and wordmark, one lockup), a search jump field (up to 420px), and actions; the title stacks a 17px bold name over a 13px ink-3 subtitle. Back is a quiet text button with a chevron.
- **Phone:** the main action sits in a fixed bottom bar over a ground-coloured fade; the menu becomes a bottom sheet.

### Machine line (signature)
A machine's ink line plate (38px, 18px bold white name, 22px line swatch) with its line running down from the swatch through each stop. Each stop shows the product logo on a small white tile, the prompt in bold, the elapsed time right-aligned, the state word and mono activity line, then repo with GitHub mark. A working stop's segment carries a white pulse that runs down the line (1.9s loop); a stop that changes state plays its new pictogram once (520ms scale and turn). Both are static under reduced motion. An offline machine: dashed grey line, outlined plate, a hollow terminus with "Cannot reach".

### Needs you board (signature)
One amber plate (12px, 4px inner padding) above the map: a 17px heading with the needs-you mark, then one row per waiting agent with product logo, prompt, mono question in on-board-2, machine line badge and a 20px bold elapsed time at the right edge. Rows split by on-board seams. When nothing waits, a quiet outlined strip replaces it.

### Copying from the terminal
- **Select text:** a copy icon in the agent bar opens the screen and scrollback as plain text on term, over the terminal, with a term-2 header holding the hint, a Copy button and Done. Copy takes the selection, or everything when nothing is selected. This is the way on a phone.
- **Under mouse tracking:** Shift-drag selects (Option-drag on a Mac); Cmd/Ctrl+C copies a selection, and Ctrl+C with none is still an interrupt. Right-click over a selection shows one Copy button on term-3. "Copy on select" in the More menu is off by default.
- **Agent copy (OSC 52):** copied at once only during a user gesture; otherwise a needs-toned banner asks first.

### Terminal keyboard
- **Focus:** the terminal takes the keyboard when the agent page opens, on switching agents, when the window or tab comes back and after a re-attach, unless a field, contenteditable, dialog, menu, popover or Search has it (`terminal-focus.ts`).
- **Focus state:** signal-blue corner brackets 4px inside the terminal's edge, drawn over the grid so nothing moves.
- **Jump back:** I, pressed outside the terminal and any field. While the keyboard is elsewhere the footer's end shows the I key hint; it is hidden (not removed) while the terminal has it, and on touch screens.

### Agent screen dock (signature)
The ports and browser beside the terminal, on term-2 with a one-seam left edge.
- **Browser card:** a 12px hairline plate holding a live 16:10 picture of the sandbox's Chrome (top-aligned cover, 8px radius, term well), a Live badge pinned 8px in at the top left, then the page title (15px bold, two lines) and URL (13px term-ink-3). The Live badge is a 22px brand-ink plate with a 7px ok dot. Chrome off: a dashed frame, a line of explanation and a secondary Start button.
- **Port rows:** every port is a row of one hairline plate, rows split by seams. The row itself opens the page (44px, 48px below 1040px): an ink port plate with the number, the page title in 15px bold (an untitled page in 600 term-ink-3), the kind at 13px. A quiet 44px icon action at the right opens the sandbox browser or copies a command; it shows its edge only on hover, focus or press. Pressed fills term-ink.
- **Port plate:** a port's number on a 22px brand-ink plate (6px radius, 12px bold white, a 1px inner white edge at 20%), like a platform number.
- **States:** a new port carries a term-ink "New" flag and its plate turns in once (520ms arrive); a closed port dims to 60%, strikes its number and carries an outlined "Closed" flag. A port that did not open shows a danger line with advice, and a mono command well (term ground, 12px) that breaks only between words.
- **Network note:** a 13px term-ink-3 line with a server icon, shown when pages load only on the machine's own network or tailnet.
- **Bar toggle:** the only panel icon on the agent screen: an icon button whose pressed state fills term-3 while the dock is open; closed, it carries a count of live ports and a dot when a new port arrived. The browser button lights an ok dot while Chrome runs.

### Phone rail and sheet
- **Rail:** port cards (48px, 96 to 168px wide, 8px hairline) scroll sideways with snap, each showing the port plate and a two-line 12px title; when more cards sit past the edge they fade over the last 36px before a fixed 44px "all ports" button. A 12px network note sits below.
- **Sheet:** a bottom sheet (16px, term-3, Menu shadow, grab handle) with the browser as a row (136px live picture beside its title) and the port rows below.

### Browser view
The pages a sandbox serves sit as 36px hairline jump chips under the address bar (term-2 ground, 13px 600, up to 240px with an ellipsis); the current page lifts to term-ink.

### Resize dialog
Opened from the agent screen's More menu ("Resize sandbox", the project and machine as a 13px subtitle, a close button); the same panel sits under Resources in sandbox settings. A 420px popover under the bar on desks, a bottom sheet on phones, on the night platform.
- **Rows:** one per size (CPUs, Memory, Disk), 20px apart, no seams. The 14px semibold name on the left; on the right the value, or "was → new" with the old value in ink-3 and the new one in accent-text.
- **Preset chips:** the main way to pick: round sizes the slider reaches (1 / 2 / 4 / 8 / 16 CPUs; 2 / 4 / 8 / 16 / 32 GB memory; 8 / 16 / 32 / 64 / 128 GB disk, only above the disk's size). 32px chips on desks; on phones they share the row equally at 44px. The current value is the pressed chip.
- **Slider:** for the steps between, arrow keys and Home/End included. A 4px rail at 14% ink, filled ink up to the value, an 18px thumb (24px on phones, in a 44px track) with a 2px ink edge. A 2px ink-3 tick marks memory in use. Where a change would restart the sandbox, a 12px band at 16% ink runs from a 2px notch to the end, labelled "restarts" in 12px at the notch (at the end when the notch is in the last 30%); the label turns ink once the value is past it. No hatching, no end rings.
- **Context:** one 13px ink-3 line per size ("1.3 GB in use · 14 GB free on machine-a", "Grows only · 60 GB free on machine-a"); an info button (24px, 44px press area) opens a small card with the rest: what the machine may promise, what other sandboxes hold, where restarts begin.
- **Footer:** sticky under a seam: one 14px line saying what Resize does (ok check "Applies live; the agents keep running.", ink refresh "Restarts the sandbox once; the agents resume.", danger for the machine's refusal, ink-3 "Pick a new size." when nothing moved), dimmed while the machine replans; warnings in 13px ink-3 below; errors in danger text; then Cancel (Reset in settings) and the primary Resize, right-aligned at 40px, each half the row at 48px on phones. A disabled button here is the same plate at 45% opacity, not a dashed outline.

### Line badge
A 24px ink badge with the line swatch and a 12px bold machine name, used wherever an agent is named away from its line.

## Do's and Don'ts

### Do:
- **Do** give each new machine the next line colour in fleet order and use that colour everywhere the machine appears.
- **Do** draw status with the state marks, sized by urgency, with needs you always largest; never a spinner for an agent's state.
- **Do** use tabular figures for every number and right-align elapsed times to the row edge.
- **Do** separate with one-device-pixel seams and keep the 4px stroke for lines only.
- **Do** show focus as corner brackets and pressed as an ink fill.
- **Do** isolate destructive actions with empty space, not with colour alone.
- **Do** stop every animation under prefers-reduced-motion; the map must read fully static.
- **Do** put a port's number on an ink port plate and make the whole row open it; secondary actions are quiet 44px icons.
- **Do** keep the agent screen on the term family in both themes.

### Don't:
- **Don't** lay agents out as a grid of identical cards or a settings-style list.
- **Don't** use amber at scale for anything except needs-you content.
- **Don't** put grey text on the amber board; use on-board and on-board-2.
- **Don't** cast shadows on the map; shadows belong only to floating overlays.
- **Don't** use monospace for anything that is not code, a command or terminal output.
- **Don't** use uppercase labels, eyebrows or positive tracking above headings.
- **Don't** load fonts or logos from a third party; every asset ships with the app.
