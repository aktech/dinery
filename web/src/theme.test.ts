import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { applyTheme, nextTheme, resolveTheme, savedTheme, saveTheme, themeControl } from "./theme.ts";

/** Each rule written for a dark system as [selector, body], and every rule in the sheet. */
function darkRules(css: string) {
	const rules = (s: string) => [...s.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => [m[1].trim(), m[2].replace(/\s+/g, " ").trim()] as const);
	const dark: (readonly [string, string])[] = [];
	const open = "@media (prefers-color-scheme: dark) {";
	for (let i = css.indexOf(open); i >= 0; i = css.indexOf(open, i + 1)) {
		let depth = 0;
		let j = i + open.length - 1;
		do depth += css[j] === "{" ? 1 : css[j] === "}" ? -1 : 0;
		while (depth > 0 && ++j < css.length);
		dark.push(...rules(css.slice(i + open.length, j)));
	}
	return { dark, all: rules(css) };
}

for (const sheet of ["styles.css", "changes.css", "riso.css"])
	test(`every dark rule in ${sheet} yields to a forced Light and has a forced Dark twin`, () => {
		const { dark, all } = darkRules(readFileSync(new URL(sheet, import.meta.url), "utf8"));
		for (const [sel, body] of dark) {
			const parts = sel.split(",").map((s) => s.trim());
			for (const p of parts) assert.ok(p.startsWith(':root:not([data-theme="light"])'), `${p} still applies when Light is forced`);
			const twin = parts.map((p) => p.replace(':root:not([data-theme="light"])', ':root[data-theme="dark"]')).join(", ");
			assert.ok(
				all.some(([s, b]) => s.split(",").map((x) => x.trim()).join(", ") === twin && b === body),
				`no identical ${twin} rule for a forced Dark`,
			);
		}
	});

/** A Storage stand-in: a Map, or one whose every call throws (private mode, blocked storage). */
function memory(): Pick<Storage, "getItem" | "setItem"> {
	const m = new Map<string, string>();
	return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v) };
}
const blocked: Pick<Storage, "getItem" | "setItem"> = {
	getItem: () => {
		throw new Error("SecurityError");
	},
	setItem: () => {
		throw new Error("QuotaExceededError");
	},
};

test("a device with no choice yet starts light", () => {
	assert.equal(savedTheme(memory()), "light");
});

test("the chosen theme is remembered on this device", () => {
	const s = memory();
	for (const t of ["light", "dark", "system"] as const) {
		saveTheme(t, s);
		assert.equal(savedTheme(s), t);
	}
});

test("blocked storage or a stray value falls back to Light without throwing", () => {
	assert.equal(savedTheme(blocked), "light");
	assert.doesNotThrow(() => saveTheme("dark", blocked));
	const s = memory();
	s.setItem("dine.theme", "sepia");
	assert.equal(savedTheme(s), "light");
});

test("the header button steps System, Light, Dark and back to System", () => {
	assert.deepEqual([nextTheme("system"), nextTheme("light"), nextTheme("dark")], ["light", "dark", "system"]);
});

test("System shows what the device prefers; Light and Dark ignore it", () => {
	assert.equal(resolveTheme("system", false), "light");
	assert.equal(resolveTheme("system", true), "dark");
	for (const dark of [false, true]) {
		assert.equal(resolveTheme("light", dark), "light");
		assert.equal(resolveTheme("dark", dark), "dark");
	}
});

/** Just enough of a document: <html>'s attributes and the two theme-color metas from index.html. */
function page() {
	const attrs = new Map<string, string>();
	const metas = [
		{ media: "(prefers-color-scheme: light)", content: "#f3f3f4" },
		{ media: "(prefers-color-scheme: dark)", content: "#0e0e0e" },
	].map((m) => ({ content: m.content, getAttribute: (n: string) => (n === "media" ? m.media : null) }));
	return {
		doc: {
			documentElement: { setAttribute: (k: string, v: string) => void attrs.set(k, v), removeAttribute: (k: string) => void attrs.delete(k) },
			querySelectorAll: (sel: string) => (sel === 'meta[name="theme-color"]' ? metas : []),
		},
		theme: () => attrs.get("data-theme"),
		bars: () => metas.map((m) => m.content),
	};
}

test("a forced theme marks <html> and paints the status bar in its ground under either system preference", () => {
	const p = page();
	applyTheme("dark", p.doc);
	assert.equal(p.theme(), "dark");
	assert.deepEqual(p.bars(), ["#0e0e0e", "#0e0e0e"]);
	applyTheme("light", p.doc);
	assert.equal(p.theme(), "light");
	assert.deepEqual(p.bars(), ["#f3f3f4", "#f3f3f4"]);
});

/** A prefers-color-scheme query whose answer the test flips. */
function system(dark: boolean) {
	const fns = new Set<() => void>();
	return {
		get matches() {
			return dark;
		},
		addEventListener: (_: "change", f: () => void) => void fns.add(f),
		removeEventListener: (_: "change", f: () => void) => void fns.delete(f),
		flip() {
			dark = !dark;
			for (const f of fns) f();
		},
	};
}

test("choosing a theme applies it, remembers it and tells whoever repaints", () => {
	const p = page();
	const store = memory();
	const themes = themeControl({ store, doc: p.doc, media: system(false) });
	let told = 0;
	themes.subscribe(() => told++);
	themes.set("dark");
	assert.equal(themes.get(), "dark");
	assert.equal(p.theme(), "dark");
	assert.equal(savedTheme(store), "dark");
	assert.equal(told, 1);
});

test("a system switch reaches listeners, so the terminal repaints while on System", () => {
	const media = system(false);
	const themes = themeControl({ store: memory(), doc: page().doc, media });
	let told = 0;
	const stop = themes.subscribe(() => told++);
	media.flip();
	assert.equal(told, 1);
	stop();
	media.flip();
	themes.set("light");
	assert.equal(told, 1);
});

test("System clears the mark and gives each preference its own status bar again", () => {
	const p = page();
	applyTheme("dark", p.doc);
	applyTheme("system", p.doc);
	assert.equal(p.theme(), undefined);
	assert.deepEqual(p.bars(), ["#f3f3f4", "#0e0e0e"]);
});

test("a choice repaints inside a view transition where the browser has one", () => {
	const calls: string[] = [];
	const doc = {
		documentElement: { setAttribute: (k: string, v: string) => void calls.push(`${k}=${v}`), removeAttribute: () => {} },
		querySelectorAll: () => [],
		startViewTransition: (f: () => void) => {
			calls.push("transition");
			f();
		},
	};
	const store = { getItem: () => null, setItem: () => {} };
	const media = { addEventListener: () => {}, removeEventListener: () => {} };
	themeControl({ store, doc, media }).set("dark");
	assert.deepEqual(calls, ["transition", "data-theme=dark"]);
});

test("a theme saved by another page of this site (the landing page around the demo) is shown and repaints the terminal", () => {
	const p = page();
	const store = memory();
	const fns: ((e: { key: string | null }) => void)[] = [];
	const events = { addEventListener: (_: "storage", f: (e: { key: string | null }) => void) => void fns.push(f) };
	const themes = themeControl({ store, doc: p.doc, media: system(false), events });
	let told = 0;
	themes.subscribe(() => told++);
	store.setItem("dine.theme", "dark");
	for (const f of fns) f({ key: "dine.theme" });
	assert.equal(themes.get(), "dark");
	assert.equal(p.theme(), "dark");
	assert.equal(told, 1);
	for (const f of fns) f({ key: "something.else" });
	assert.equal(told, 1);
});
