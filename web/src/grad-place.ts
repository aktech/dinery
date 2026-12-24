// Placement systems for the noisy gradient demo: each is one rule for where grain goes and why, applied the same way
// on every page. The texture (a treatment from grad-specs.ts) gives the screens and, where the rule does not set
// them, the inks; the rule gives the place, the shape and, for the semantic rules, the inks. This file is the pure
// part (sections, statuses, the shortlist, dressing a texture); grad.tsx finds the places in the page.

import { type Layer, type Screen, type Shape } from "./grad-paint.ts";
import { INK } from "./grad-specs.ts";

export type Place = { name: string; rule: string };

/** Numbered from 0; the number is the key that picks it. */
export const PLACES: Place[] = [
	{ name: "Scattered", rule: "the first pass: a field on each panel, wherever it fell" },
	{ name: "Masthead", rule: "one band behind every page's header; its ink says which section you are in" },
	{ name: "Attention", rule: "colour only where you must act" },
	{ name: "Status inks", rule: "each status its own ink and screen on every row, card and pill; idle prints nothing" },
	{ name: "Horizon", rule: "one light rising from the foot of every page, the same height everywhere" },
	{ name: "Spine", rule: "only the sidebar is printed, in the ink of the section you are in" },
	{ name: "Printed cards", rule: "every card washed from its top right corner; the page itself stays paper" },
	{ name: "Empty moments", rule: "colour only where there is nothing yet: empty pages and sign in" },
	{ name: "Frame", rule: "a printed edge round the whole window, the same on every page" },
	{ name: "Whole page", rule: "one wash across the whole window, the same on every page; no patches" },
];

/** The twelve textures the arrows step through, across the families (numbers in grad-specs.ts, from 1). */
export const SHORTLIST = [1, 3, 11, 21, 32, 39, 44, 53, 61, 71, 98, 101];

export type Section = "chat" | "agents" | "runs" | "library" | "fleet" | "settings";

/** Each section's ink and its second ink (for textures that overprint two). */
export const SECTION_INKS: Record<Section, readonly [string, string]> = {
	chat: [INK.ember, INK.sun],
	agents: [INK.teal, INK.aqua],
	runs: [INK.purple, INK.violet],
	library: [INK.pink, INK.coral],
	fleet: [INK.blue, INK.aqua],
	settings: [INK.ochre, INK.sun],
};

/** The section a page (its data-view) is in, as the sidebar groups them. */
export function sectionOf(view: string): Section {
	if (view === "chat" || view === "calls" || view === "call") return "chat";
	if (/^(workflow|schedule)/.test(view)) return "runs";
	if (/^(artifact|transcript)/.test(view)) return "library";
	if (/^(hosts|network|github|device)/.test(view)) return "fleet";
	if (view === "config" || view === "profile") return "settings";
	return "agents";
}

export type Status = "needs" | "working" | "failed" | "idle";

/** The status a mark's classes name (an agent's state mark, or a screen's tone). */
export function statusOf(classes: string): Status {
	const has = (...w: string[]) => classes.split(/\s+/).some((c) => w.includes(c.replace(/^tone-/, "")));
	if (has("needs", "stalled")) return "needs";
	if (has("working", "starting")) return "working";
	if (has("failed")) return "failed";
	return "idle";
}

/** Each status's print: an ink on a screen of its own, so it reads without colour too. Idle prints nothing. */
export const STATUS_PRINT: Record<Status, { ink: string; screen: Screen } | null> = {
	needs: { ink: INK.ember, screen: { kind: "dots", cell: 5, angle: 45 } },
	working: { ink: INK.teal, screen: { kind: "stipple", px: 1.3 } },
	failed: { ink: INK.oxblood, screen: { kind: "mezz", px: 2 } },
	idle: null,
};

const valid = (v: string | null, max: number) => (v !== null && /^\d+$/.test(v) && Number(v) <= max ? Number(v) : null);

/** ?place=N in the address, else the saved one, else empty moments. */
export function placeFrom(search: string, stored: string | null, max: number): number {
	return valid(new URLSearchParams(search).get("place"), max) ?? valid(stored, max) ?? 9;
}

/** The next treatment in `list` after (or before) `n`, round the ends; `n` need not be in the list. */
export function stepIn(list: readonly number[], n: number, d: number): number {
	const s = [...list].sort((a, b) => a - b);
	if (d > 0) return s.find((v) => v > n) ?? s[0];
	return [...s].reverse().find((v) => v < n) ?? s[s.length - 1];
}

const clampReg = (v: number | undefined) => (v === undefined ? undefined : Math.max(-8, Math.min(8, v)));

/** A texture's layers put in a placement's shape: every ink fills exactly that shape (no patches of its own, so
 * colour is only ever where the rule puts it), each keeping its screen, strength and tooth; off register by a few
 * px at most. `inks` (cycled) replace the
 * texture's own. */
export function dress(base: readonly Layer[], shape: Shape, inks?: readonly string[]): Layer[] {
	return base.map((l, i) => ({
		...l,
		ink: inks ? inks[i % inks.length] : l.ink,
		shape,
		dx: clampReg(l.dx),
		dy: clampReg(l.dy),
	}));
}

/** The least contrast a text keeps over a field, from what it has on bare paper: 4.5:1 at least, body text more
 * (most of what it had, up to 7:1), and never asked for more than it had. */
export function capTarget(base: number): number {
	return base < 4.5 ? base : Math.min(7, Math.max(4.5, base * 0.6));
}

/** A shape drawn in a larger frame (W by H), seen from a box at (ox, oy) in it. */
export const shift =
	(shape: Shape, ox: number, oy: number, W: number, H: number): Shape =>
	(x, y) =>
		shape(x + ox, y + oy, W, H);
