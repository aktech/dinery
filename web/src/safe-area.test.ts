// The iOS app and a Home Screen web app lay the page edge to edge (viewport-fit=cover): a surface that stays put
// (position fixed or sticky) draws under the status bar, the home bar or a side notch unless it pads or places itself
// by the safe-area tokens (--safe-t, --safe-r, --safe-b, --safe-l in styles.css, from env(safe-area-inset-*)). Every
// such rule either uses them, or says in a `/* safe-area: ... */` comment why it need not (a backdrop under
// everything, a popover placed beside its button, a bar sticky inside a panel that pads). tests/safe-area.mjs checks
// the result in a browser at 390 x 844 with an iPhone's insets.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const here = new URL(".", import.meta.url).pathname;

function cssFiles(dir: string): string[] {
	return readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? cssFiles(join(dir, e.name)) : e.name.endsWith(".css") ? [join(dir, e.name)] : []));
}

/** The rules of `css` that stay put and say nothing of the safe area, as "file:line selector". */
export function unsafeRules(file: string, css: string): string[] {
	const out: string[] = [];
	// Innermost blocks: a rule's declarations (media queries hold rules, not declarations).
	for (const m of css.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
		const body = m[2];
		if (!/position:\s*(fixed|sticky)/.test(body)) continue;
		if (body.includes("var(--safe-") || /\/\*\s*safe-area:/.test(body)) continue;
		const line = css.slice(0, m.index! + m[1].length).split("\n").length;
		out.push(`${file}:${line} ${m[1].trim().split("\n").pop()}`);
	}
	return out;
}

test("a rule that stays put uses the safe-area tokens, or says why it need not", () => {
	assert.deepEqual(unsafeRules("a.css", ".bar { position: fixed; top: 0; }"), ["a.css:1 .bar"]);
	assert.deepEqual(unsafeRules("a.css", ".bar { position: fixed; top: var(--safe-t); }"), []);
	assert.deepEqual(unsafeRules("a.css", ".scrim { position: fixed; inset: 0; /* safe-area: a backdrop */ }"), []);
	assert.deepEqual(unsafeRules("a.css", "@media (max-width: 1px) {\n.x { position: sticky; bottom: 0; }\n}"), ["a.css:2 .x"]);
});

test("every surface in the app that stays put clears the status bar, the home bar and the notch", () => {
	const bad = cssFiles(here).flatMap((f) => unsafeRules(f.slice(here.length), readFileSync(f, "utf8")));
	assert.deepEqual(bad, [], "pad or place these by var(--safe-*), or add /* safe-area: why */ to the rule");
});
