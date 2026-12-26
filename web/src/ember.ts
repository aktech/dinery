// The ember, the UI's one warm colour, in eight shades to choose between: ?ember=N in the address, else the one this
// browser chose, else the brand's own. Every variant the sheets use (hover, soft, text, the words on it, its lit and
// deep faces) is derived here from the one shade, and set as tokens on the page's root, so a change reaches every
// field, button and picture at once. The logo's chevron keeps its official colour.

import { contrast, hex, type RGB } from "./grad-paint.ts";

export const SHADES = [
	{ name: "Ember", hex: "#ff6b3d" },
	{ name: "Tangerine", hex: "#ff8a1f" },
	{ name: "Persimmon", hex: "#f55a30" },
	{ name: "Vermilion", hex: "#d43c24" },
	{ name: "Burnt orange", hex: "#c0501a" },
	{ name: "Rust", hex: "#a8421c" },
	{ name: "Apricot", hex: "#f7944d" },
	{ name: "Safety orange", hex: "#ff5f00" },
] as const;

const valid = (v: string | null) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n >= 1 && n <= SHADES.length ? n : null;
};

export function emberFrom(search: string, stored: string | null): number {
	return valid(new URLSearchParams(search).get("ember")) ?? valid(stored) ?? 1;
}

/** Shift with a digit key picks a shade (by the key's place, so a layout's shifted symbol does not matter). */
export function emberForKey(e: { code: string; shiftKey: boolean }): number | null {
	const m = /^Digit(\d)$/.exec(e.code);
	return e.shiftKey && m ? valid(m[1]) : null;
}

const INK = "#2a241b";
const WHITE = "#ffffff";
const LIGHT_GROUNDS = ["#efe8da", "#e8e0d0", "#f6f1e7"];
const DARK_GROUNDS = ["#211c15", "#2a241b", "#2e281f"];
const ROOM = "#1f1a14";

const toHex = (c: RGB) => `#${c.map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, "0")).join("")}`;
const mix = (a: RGB, b: RGB, t: number): RGB => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

/** The shade moved toward `to` in small steps until it holds 6:1 on every ground: AA's 4.5 with room for the
 * page's grain, which darkens light grounds and lightens dark ones a little. */
function readable(c: RGB, to: RGB, grounds: string[]): string {
	for (let t = 0; t <= 1; t += 0.02) {
		const m = mix(c, to, t);
		if (grounds.every((g) => contrast(m, hex(g)) >= 6)) return toHex(m);
	}
	return toHex(to);
}

/** Every ember token for a shade in a theme. */
export function tokens(shade: string, scheme: "light" | "dark"): Record<string, string> {
	const c = hex(shade);
	// The words on it: ink or white, whichever reads better.
	const ink = contrast(hex(INK), c) >= contrast(hex(WHITE), c);
	const on = ink ? INK : WHITE;
	// Hover moves away from the words, so they hold on it too.
	const hover = toHex(mix(c, ink ? hex(WHITE) : [0, 0, 0], 0.12));
	const ground = scheme === "light" ? hex("#efe8da") : hex("#211c15");
	const text = scheme === "light" ? readable(c, hex(INK), LIGHT_GROUNDS) : readable(c, hex(WHITE), DARK_GROUNDS);
	const glow = readable(c, hex(WHITE), [ROOM]);
	const soft = toHex(mix(ground, c, scheme === "light" ? 0.18 : 0.24));
	const [r, g, b] = c.map((v) => Math.round(v * 255));
	return {
		"--ember": shade,
		"--ember-rgb": `${r} ${g} ${b}`,
		"--ember-on": on,
		"--ember-hover": hover,
		"--ember-soft": soft,
		"--ember-text": text,
		"--ember-glow": glow,
		"--ember-lit": toHex(mix(c, hex(WHITE), 0.2)),
		"--ember-deep": toHex(mix(c, [0, 0, 0], 0.16)),
		"--accent": shade,
		"--accent-hover": hover,
		"--accent-ink": on,
		"--accent-soft": soft,
		"--accent-text": text,
		"--ri-ember": shade,
	};
}
