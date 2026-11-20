// WCAG AA over the colour tokens, in both themes: 4.5:1 for text (1.4.3),
// 3:1 for control edges, focus marks and selected states (1.4.11).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const DARK = ':root[data-theme="dark"]';
/** The terminal, its dock and menus: a dark scope that re-tokens the page in either theme. */
const TERM = ".term-screen";

/** The custom properties after the sheets cascade, for the top-level rules whose selector is in scopes.
 * Each scope wins over the ones before it (a closer element, or a more specific :root), whatever the source order. */
function tokens(scopes: string[]): Map<string, string> {
	const by = new Map(scopes.map((sc) => [sc, new Map<string, string>()]));
	for (const sheet of ["styles.css", "motion.css", "changes.css", "schedules.css", "bulk.css", "notifications.css"]) {
		const css = readFileSync(new URL(sheet, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
		// Top-level rules only: the dark @media blocks are twins of the forced-dark rules (theme.test.ts).
		let depth = 0;
		let start = 0;
		let sel = "";
		for (let i = 0; i < css.length; i++) {
			if (css[i] === "{") {
				if (depth === 0) sel = css.slice(start, i).trim();
				depth++;
				start = i + 1;
			} else if (css[i] === "}") {
				depth--;
				if (depth === 0) {
					for (const m of by.has(sel) ? css.slice(start, i).matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g) : []) by.get(sel)!.set(m[1], m[2].trim());
				}
				start = i + 1;
			} else if (css[i] === ";" && depth === 0) start = i + 1;
		}
	}
	return new Map([...by.values()].flatMap((m) => [...m]));
}

type Rgba = [number, number, number, number];

function parse(value: string, t: Map<string, string>, seen = 0): Rgba {
	const v = value.replace(/var\((--[\w-]+)\)/g, (_, name) => {
		assert.ok(seen < 10 && t.has(name), `unresolved ${name}`);
		return t.get(name)!;
	});
	if (v !== value) return parse(v, t, seen + 1);
	let m = v.match(/^#([0-9a-f]{6})$/i);
	if (m) return [0, 2, 4].map((i) => parseInt(m![1].slice(i, i + 2), 16)).concat(1) as Rgba;
	m = v.match(/^#([0-9a-f]{3})$/i);
	if (m) return [...m[1]].map((c) => parseInt(c + c, 16)).concat(1) as Rgba;
	m = v.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)$/);
	if (m) return [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]];
	throw new Error(`not a colour: ${value}`);
}

/** A colour drawn over an opaque ground. */
function over([r, g, b, a]: Rgba, [R, G, B]: Rgba): Rgba {
	return [r * a + R * (1 - a), g * a + G * (1 - a), b * a + B * (1 - a), 1];
}

/** A ground token as drawn: the sidebar's tints lie on the sidebar, every other ground on the page. */
function ground(bg: string, t: Map<string, string>): Rgba {
	const page = over(parse("var(--canvas)", t), [255, 255, 255, 1]);
	const under = bg.startsWith("--sb-") && bg !== "--sb-bg" ? over(parse("var(--sb-bg)", t), page) : [255, 255, 255, 1] as Rgba;
	return over(parse(`var(${bg})`, t), under);
}

function luminance([r, g, b]: Rgba): number {
	const lin = (c: number) => ((c /= 255) <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
	return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

export function ratio(fg: Rgba, bg: Rgba): number {
	const [a, b] = [luminance(fg), luminance(bg)].sort((x, y) => y - x);
	return (a + 0.05) / (b + 0.05);
}

const TEXT = 4.5;
const UI = 3;

/** [foreground, background, minimum]: every pair the app draws. Grounds are tokens too. */
const grounds = ["--canvas", "--surface", "--surface-2", "--surface-3", "--field"];
const pairs: [string, string, number][] = [
	// Body and quiet text on every ground, including a field and a hovered row.
	...["--ink", "--ink-2", "--ink-3", "--ink-4"].flatMap((fg) => grounds.map((bg) => [fg, bg, TEXT] as [string, string, number])),
	["--accent-text", "--surface", TEXT],
	["--accent-text", "--canvas", TEXT],
	["--accent-text", "--accent-soft", TEXT],
	["--accent-ink", "--accent", TEXT],
	["--action-ink", "--action", TEXT],
	["--action-ink", "--action-hover", TEXT],
	// State text: Needs you, failed, done.
	...["--needs", "--danger", "--ok"].flatMap((fg) => ["--surface", "--canvas", "--surface-2"].map((bg) => [fg, bg, TEXT] as [string, string, number])),
	["--needs", "--needs-soft", TEXT],
	["--danger", "--danger-soft", TEXT],
	["--ok", "--ok-soft", TEXT],
	// Sidebar rows, labels and counts, at rest, hovered, current and in its search field.
	...["--sb-text", "--sb-strong", "--sb-label", "--sb-muted"].flatMap((fg) => ["--sb-bg", "--sb-row", "--sb-active", "--field"].map((bg) => [fg, bg, TEXT] as [string, string, number])),
	// Credential tags: each colour's text on its pill.
	...Array.from({ length: 8 }, (_, i) => [`--tag-${i + 1}-ink`, `--tag-${i + 1}-bg`, TEXT] as [string, string, number]),
	["--sb-icon", "--sb-bg", UI],
	["--sb-icon", "--sb-row", UI],
	["--sb-active-ink", "--sb-active", TEXT],
	// The current row's icon is the accent; the focus ring shows on any row.
	["--sb-active-icon", "--sb-active", UI],
	...["--sb-row", "--sb-active"].map((bg) => ["--focus", bg, UI] as [string, string, number]),
	// The terminal's quiet text, on the terminal, its bars and its dock.
	...["--term-ink-2", "--term-ink-3"].flatMap((fg) => ["--term", "--term-2", "--term-3"].map((bg) => [fg, bg, TEXT] as [string, string, number])),
	// The edge of every field and button, against what it sits on.
	...["--canvas", "--surface", "--surface-2", "--field", "--sb-bg"].map((bg) => ["--control-edge", bg, UI] as [string, string, number]),
	// Focus marks.
	...["--canvas", "--surface", "--surface-2", "--field", "--sb-bg"].map((bg) => ["--focus", bg, UI] as [string, string, number]),
	// Segmented control: the others' quiet text and hovered text on the track; the chosen one's on its raised plate.
	["--ink-3", "--seg-track", TEXT],
	["--ink", "--seg-track", TEXT],
	["--ink", "--seg-plate", TEXT],
	// The chosen tab or pill elsewhere: an accent plate on the track and on the card.
	["--accent", "--surface-2", UI],
	["--accent", "--surface", UI],
	// Run strip cells, a non-text mark per run: done, failed, running, and the edge of a skipped one, on every card.
	...["--run-good", "--run-bad", "--run-live", "--run-quiet-edge"].flatMap((fg) => ["--canvas", "--surface", "--surface-2"].map((bg) => [fg, bg, UI] as [string, string, number])),
	// Switch: the off track and the on track against the card; the thumb against both tracks.
	["--switch-off", "--surface", UI],
	["--switch-on", "--surface", UI],
	["--switch-thumb", "--switch-off", UI],
	["--switch-thumb", "--switch-on", UI],
];

const themes: [string, string[]][] = [
	["light", [":root"]],
	["dark", [":root", DARK]],
	["terminal in light", [":root", TERM]],
	["terminal in dark", [":root", DARK, TERM]],
];
for (const [theme, scopes] of themes)
	test(`${theme}: every token pair meets WCAG AA`, () => {
		const t = tokens(scopes);
		const fails: string[] = [];
		// The sidebar and segmented controls never sit in the terminal.
		for (const [fg, bg, min] of pairs.filter((pair) => !(scopes.includes(TERM) && pair.some((t) => typeof t === "string" && (t.startsWith("--sb-") || t.startsWith("--seg-")))))) {
			try {
				const g = ground(bg, t);
				const r = ratio(over(parse(`var(${fg})`, t), g), g);
				if (r < min) fails.push(`${fg} on ${bg}: ${r.toFixed(2)} < ${min}`);
			} catch (e) {
				fails.push(`${fg} on ${bg}: ${(e as Error).message}`);
			}
		}
		assert.deepEqual(fails, []);
	});

/** Text in three steps, as in a native sidebar: primary near-white (dark) or near-black (light), secondary
 * a step down, labels dimmer again. AA alone let every row sit at a mid grey (6.7:1 in the dark sidebar). */
const PRIMARY = 12;
const SECONDARY = 9;
for (const [theme, scopes] of themes.filter(([, s]) => !s.includes(TERM)))
	test(`${theme}: text reads primary, secondary, then labels`, () => {
		const t = tokens(scopes);
		const r = (fg: string, bg: string) => {
			const g = ground(bg, t);
			return ratio(over(parse(`var(${fg})`, t), g), g);
		};
		const fails: string[] = [];
		const atLeast = (fg: string, bg: string, min: number) => r(fg, bg) < min && fails.push(`${fg} on ${bg}: ${r(fg, bg).toFixed(2)} < ${min}`);
		for (const bg of ["--canvas", "--surface"]) atLeast("--ink", bg, PRIMARY), atLeast("--ink-2", bg, SECONDARY);
		for (const bg of ["--sb-bg", "--sb-row"]) atLeast("--sb-text", bg, PRIMARY), atLeast("--sb-strong", bg, PRIMARY);
		// A section's rows, a step under its heading; hovered, they turn full ink, so only the ground counts.
		atLeast("--sb-muted", "--sb-bg", SECONDARY);
		// Labels stay AA but clearly dimmer than the rows they head.
		for (const [label, text, bg] of [["--sb-label", "--sb-text", "--sb-bg"], ["--ink-3", "--ink-2", "--surface"], ["--ink-4", "--ink-3", "--surface"]])
			if (r(label, bg) > r(text, bg) * 0.8) fails.push(`${label} (${r(label, bg).toFixed(2)}) is not dimmer than ${text} (${r(text, bg).toFixed(2)}) on ${bg}`);
		assert.deepEqual(fails, []);
	});

/** Hue saturation (HSL) of an opaque colour, 0 for a grey. */
function saturation([r, g, b]: Rgba): number {
	const [mx, mn] = [Math.max(r, g, b) / 255, Math.min(r, g, b) / 255];
	const l = (mx + mn) / 2;
	return mx === mn ? 0 : (mx - mn) / (1 - Math.abs(2 * l - 1));
}

/** Hovered and current sidebar rows are tints of the ink, as in Linear: no coloured plate behind text,
 * the current row a step stronger than a hovered one, both still close to the sidebar's own ground. */
for (const [theme, scopes] of themes.filter(([, s]) => !s.includes(TERM)))
	test(`${theme}: hovered and current sidebar rows are quiet neutral tints`, () => {
		const t = tokens(scopes);
		const bg = ground("--sb-bg", t);
		const [hover, current] = ["--sb-row", "--sb-active"].map((n) => ground(n, t));
		const fails: string[] = [];
		for (const [name, c] of [["--sb-row", hover], ["--sb-active", current]] as const) {
			if (saturation(c) > 0.15) fails.push(`${name} is a coloured fill (saturation ${saturation(c).toFixed(2)})`);
			if (ratio(c, bg) > 1.3) fails.push(`${name} is loud: ${ratio(c, bg).toFixed(2)}:1 against the sidebar`);
		}
		if (ratio(current, bg) <= ratio(hover, bg)) fails.push("the current row is not a step stronger than a hovered one");
		assert.deepEqual(fails, []);
	});

test("ratio matches the WCAG reference values", () => {
	assert.equal(ratio([0, 0, 0, 1], [255, 255, 255, 1]).toFixed(2), "21.00");
	assert.equal(ratio([118, 118, 118, 1], [255, 255, 255, 1]).toFixed(2), "4.54");
});
