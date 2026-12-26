// The blues of direction 4 (look.css), its one colour family, to choose between: ?blue=N in the address, else the one
// this browser chose, else the first. As with the ember (ember.ts), every variant the sheets use is derived here from
// the one shade and set as tokens on the page's root: the mid blue for links, focus and state, a light tint for the
// feature cards and the current nav item, a deep blue for marks on that tint. The ember's tokens follow the blue in
// this direction, so nothing orange is left on the page; the logo keeps its official colours.

import { contrast, hex } from "./grad-paint.ts";
import { mix, readable, toHex } from "./ember.ts";

export const BLUES = [
	{ name: "Sky", hex: "#38a3e8" },
	{ name: "Powder", hex: "#7fb0dd" },
	{ name: "Cornflower", hex: "#6495ed" },
	{ name: "Azure", hex: "#1e88f0" },
	{ name: "Cerulean", hex: "#0a7cb0" },
	{ name: "Cobalt", hex: "#0047ab" },
	{ name: "Royal", hex: "#3a62e0" },
	{ name: "Ultramarine", hex: "#2b3fd6" },
	{ name: "Steel", hex: "#3f6f9c" },
	{ name: "Denim", hex: "#1a5fb4" },
	{ name: "Ink blue", hex: "#1d3a6b" },
	{ name: "Electric", hex: "#1f5cff" },
] as const;

/** The grounds the blue's words must read on: the page, the cards and the tiles. */
export const GROUNDS = { light: ["#fafaf7", "#ffffff", "#f1f1ee"], dark: ["#111111", "#1a1a19", "#222220"] } as const;

const INK = "#111111";
const PAPER = "#f2f2ef";
const WHITE = "#ffffff";

export function blueFrom(search: string, stored: string | null): number {
	const ok = (v: string | null) => (v !== null && /^\d+$/.test(v) && Number(v) >= 1 && Number(v) <= BLUES.length ? Number(v) : null);
	return ok(new URLSearchParams(search).get("blue")) ?? ok(stored) ?? 1;
}

/** Every blue token for a shade in a theme, and the ember's and accent's set to them. */
export function tokens(shade: string, scheme: "light" | "dark"): Record<string, string> {
	const c = hex(shade);
	const inkOn = contrast(hex(INK), c) >= contrast(hex(WHITE), c);
	const on = inkOn ? INK : WHITE;
	const hover = toHex(mix(c, inkOn ? hex(WHITE) : [0, 0, 0], 0.12));
	const light = scheme === "light";
	const grounds = [...GROUNDS[scheme]];
	const text = light ? readable(c, hex(INK), grounds) : readable(c, hex(WHITE), grounds);
	const tint = toHex(mix(hex(light ? "#fafaf7" : INK), c, light ? 0.32 : 0.26));
	const deep = light ? readable(c, hex(INK), [tint]) : readable(c, hex(WHITE), [tint]);
	const [r, g, b] = c.map((v) => Math.round(v * 255));
	return {
		"--blue": shade,
		"--blue-rgb": `${r} ${g} ${b}`,
		"--blue-on": on,
		"--blue-hover": hover,
		"--blue-text": text,
		"--blue-tint": tint,
		"--blue-tint-ink": light ? INK : PAPER,
		"--blue-deep": deep,
		"--ember": shade,
		"--ember-rgb": `${r} ${g} ${b}`,
		"--ember-on": on,
		"--ember-hover": hover,
		"--ember-soft": tint,
		"--ember-text": text,
		"--ember-glow": text,
		"--ember-lit": toHex(mix(c, hex(WHITE), 0.2)),
		"--ember-deep": deep,
		"--accent": shade,
		"--accent-hover": hover,
		"--accent-ink": on,
		"--accent-soft": tint,
		"--accent-text": text,
		"--ri-ember": shade,
	};
}
