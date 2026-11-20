// The type scale: every size and weight in the stylesheets comes from the
// tokens on :root, and the sans ships a font file for each weight token, so
// the browser never draws a faux bold or falls back to its own bold (700).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

const SHEETS = ["styles.css", "motion.css", "changes.css", "schedules.css", "bulk.css", "run-page.css", "notifications.css", "vitals.css"];
const WEIGHTS = ["--weight-regular", "--weight-medium"];
const SIZE = /^var\(--fs-[\w-]+\)$/;

type Rule = { sheet: string; at: string; selector: string; decls: [string, string][] };

/** Every rule in the sheets with its declarations, and the at-rule it sits in. */
function rules(): Rule[] {
	const out: Rule[] = [];
	for (const sheet of SHEETS) {
		const css = readFileSync(new URL(sheet, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
		const stack: string[] = [];
		let start = 0;
		for (let i = 0; i < css.length; i++) {
			if (css[i] === "{") {
				stack.push(css.slice(start, i).replace(/[^;]*;/g, "").trim());
				start = i + 1;
			} else if (css[i] === "}") {
				const selector = stack.pop()!;
				const body = css.slice(start, i);
				const decls = [...body.matchAll(/([\w-]+)\s*:\s*([^;]+)(?:;|$)/g)].map((m) => [m[1], m[2].trim()] as [string, string]);
				out.push({ sheet, at: stack.find((s) => s.startsWith("@")) ?? "", selector, decls });
				start = i + 1;
			}
		}
	}
	return out;
}

function rootTokens(): Map<string, string> {
	const t = new Map<string, string>();
	for (const r of rules()) if (r.selector === ":root" && !r.at) for (const [k, v] of r.decls) if (k.startsWith("--")) t.set(k, v);
	return t;
}

/** The weight and size a `font:` shorthand sets: a weight, if any, comes before the size. */
function shorthand(v: string): { weight?: string; size?: string } {
	if (/^(inherit|initial|unset|revert)$/.test(v)) return {};
	const parts = v.match(/var\([^)]*\)|[^\s/]+|\//g) ?? [];
	const slash = parts.indexOf("/");
	const sizeAt = slash > 0 ? slash - 1 : parts.findIndex((p) => /^(\d|var\(--fs-)/.test(p) && !/^\d00$/.test(p) && !p.startsWith("var(--weight"));
	return { weight: sizeAt > 0 ? parts[sizeAt - 1] : undefined, size: parts[sizeAt] };
}

const styleRules = () => rules().filter((r) => !r.selector.startsWith("@font-face") && r.at !== "@font-face");

test("every font weight is a weight token", () => {
	const bad: string[] = [];
	for (const r of styleRules())
		for (const [k, v] of r.decls) {
			const w = k === "font-weight" ? v : k === "font" ? shorthand(v).weight : undefined;
			if (w !== undefined && !WEIGHTS.some((t) => w === `var(${t})`)) bad.push(`${r.sheet} ${r.selector}: ${w}`);
		}
	assert.deepEqual(bad, []);
});

test("every font size is a size token", () => {
	const bad: string[] = [];
	for (const r of styleRules())
		for (const [k, v] of r.decls) {
			const s = k === "font-size" ? v : k === "font" ? shorthand(v).size : undefined;
			if (s !== undefined && !SIZE.test(s)) bad.push(`${r.sheet} ${r.selector}: ${s}`);
		}
	assert.deepEqual(bad, []);
});

test("weights are 400 for body, labels, buttons and badges, 500 for headings and the current row, and the sans ships a file for each", () => {
	const t = rootTokens();
	assert.deepEqual(
		WEIGHTS.map((w) => t.get(w)),
		["400", "500"],
	);
	// Nothing heavier: a label never reads as bold, in any stylesheet.
	assert.equal(t.get("--weight-semibold"), undefined);
	const css = readdirSync(new URL(".", import.meta.url)).filter((f: string) => f.endsWith(".css"));
	assert.deepEqual(css.filter((f: string) => readFileSync(new URL(f, import.meta.url), "utf8").includes("--weight-semibold")), []);
	const family = t.get("--font-sans")!.split(",")[0].trim();
	const faces = rules()
		.filter((r) => r.selector === "@font-face")
		.map((r) => new Map(r.decls))
		.filter((d) => d.get("font-family") === family)
		.map((d) => d.get("font-weight")!.split(/\s+/).map(Number));
	for (const w of WEIGHTS.map((w) => Number(t.get(w)))) assert.ok(faces.some(([lo, hi = lo]) => lo <= w && w <= hi), `no ${family} file for ${w}`);
});

test("elements the browser draws bold take their weight from the scale", () => {
	const set = new Set<string>();
	for (const r of styleRules())
		if (!r.at && r.decls.some(([k, v]) => k === "font-weight" && WEIGHTS.some((t) => v === `var(${t})`)))
			for (const s of r.selector.split(",")) set.add(s.trim());
	for (const tag of ["b", "strong", "th", "h1", "h2", "h3", "h4", "h5", "h6"]) assert.ok(set.has(tag), `${tag} keeps the browser's bold`);
});

test("labels and headings are sentence case, with no tracking added, but for the small capital labels over the sidebar's groups", () => {
	const bad: string[] = [];
	for (const sheet of readdirSync(new URL(".", import.meta.url)).filter((f: string) => f.endsWith(".css"))) {
		const css = readFileSync(new URL(sheet, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
		for (const m of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
			const sel = m[1].trim();
			// Small capitals spaced apart, as in the design they follow: the sidebar's group labels.
			if (sel === ".side-label") continue;
			if (/text-transform\s*:\s*uppercase/.test(m[2])) bad.push(`${sheet} ${sel}: uppercase`);
			const ls = m[2].match(/letter-spacing\s*:\s*([^;]+)/);
			if (ls && parseFloat(ls[1]) > 0) bad.push(`${sheet} ${sel}: letter-spacing ${ls[1].trim()}`);
		}
	}
	assert.deepEqual(bad, []);
});
