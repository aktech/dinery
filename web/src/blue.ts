// The blues of direction 4 (look.css), its one colour family, to choose between: ?blue=N in the address, else the one
// this browser chose, else the default (look.tsx). As with the ember (ember.ts), every variant the sheets use is derived here from
// the one shade and set as tokens on the page's root: the mid blue for links, focus and state, a light tint for the
// feature cards and the current nav item, a deep blue for marks on that tint. The ember's tokens follow the blue in
// this direction, so nothing orange is left on the page; the logo keeps its official colours.

import { contrast, hex, type RGB } from "./grad-paint.ts";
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

/** The shade made lighter, its hue and saturation kept (HSL), until it holds 6:1 on every ground: on dark grounds a
 * mix toward white would turn a deep blue grey. */
function lighter(c: RGB, grounds: string[]): string {
	const mx = Math.max(...c);
	const mn = Math.min(...c);
	const l0 = (mx + mn) / 2;
	const d = mx - mn;
	const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l0 - 1));
	let h = d === 0 ? 0 : mx === c[0] ? ((c[1] - c[2]) / d) % 6 : mx === c[1] ? (c[2] - c[0]) / d + 2 : (c[0] - c[1]) / d + 4;
	h = (h * 60 + 360) % 360;
	const rgb = (l: number): RGB => {
		const k = (1 - Math.abs(2 * l - 1)) * s;
		const x = k * (1 - Math.abs(((h / 60) % 2) - 1));
		const m = l - k / 2;
		const [r, g, b] = h < 60 ? [k, x, 0] : h < 120 ? [x, k, 0] : h < 180 ? [0, k, x] : h < 240 ? [0, x, k] : h < 300 ? [x, 0, k] : [k, 0, x];
		return [r + m, g + m, b + m];
	};
	for (let l = l0; l <= 1; l += 0.01) if (grounds.every((g) => contrast(rgb(l), hex(g)) >= 6)) return toHex(rgb(l));
	return WHITE;
}

export function blueFrom(search: string, stored: string | null, fallback = 1): number {
	const ok = (v: string | null) => (v !== null && /^\d+$/.test(v) && Number(v) >= 1 && Number(v) <= BLUES.length ? Number(v) : null);
	return ok(new URLSearchParams(search).get("blue")) ?? ok(stored) ?? fallback;
}

/** Every blue token for a shade in a theme, and the ember's and accent's set to them. */
export function tokens(shade: string, scheme: "light" | "dark"): Record<string, string> {
	const c = hex(shade);
	const inkOn = contrast(hex(INK), c) >= contrast(hex(WHITE), c);
	const on = inkOn ? INK : WHITE;
	const hover = toHex(mix(c, inkOn ? hex(WHITE) : [0, 0, 0], 0.12));
	const light = scheme === "light";
	const grounds = [...GROUNDS[scheme]];
	const text = light ? readable(c, hex(INK), grounds) : lighter(c, grounds);
	const tint = toHex(mix(hex(light ? "#fafaf7" : INK), c, light ? 0.32 : 0.26));
	const deep = light ? readable(c, hex(INK), [tint]) : lighter(c, [tint]);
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
