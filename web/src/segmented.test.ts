// The one segmented control: a radio group with one tab stop, sized to its
// words unless asked to fill, an optional icon before each label, and arrows
// that skip a segment that cannot be chosen.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import { segmentKey } from "./segmented-view.ts";

const SRC = new URL(".", import.meta.url).pathname;

async function render(body: string): Promise<Record<string, string>> {
	const out = await build({
		stdin: { contents: `import { renderToString as r } from "preact-render-to-string";\nimport { Segmented, ToggleGroup } from "./segmented";\nimport { Icon } from "./ui";\nexport default {${body}};`, resolveDir: SRC, loader: "tsx" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		logLevel: "silent",
	});
	const mod = await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
	return mod.default;
}

const OPTS = `[{ value: "a", label: "An agent", icon: <Icon.bot size={16} /> }, { value: "b", label: "A custom agent", disabled: true }, { value: "c", label: "Once" }]`;

test("a radio group whose chosen segment is the one tab stop", async () => {
	const { html } = await render(`html: r(<Segmented label="What runs" value="c" options={${OPTS}} onChange={() => {}} />)`);
	assert.match(html, /role="radiogroup"[^>]*aria-label="What runs"/);
	const radios = [...html.matchAll(/<button[^>]*role="radio"[^>]*>/g)].map((m) => m[0]);
	assert.equal(radios.length, 3);
	assert.deepEqual(radios.map((b) => /aria-checked="true"/.test(b)), [false, false, true]);
	assert.deepEqual(radios.map((b) => /tabindex="0"/.test(b)), [false, false, true]);
	assert.match(radios[1], /aria-disabled="true"/);
});

test("an option's icon comes before its words", async () => {
	const { html } = await render(`html: r(<Segmented label="What runs" value="a" options={${OPTS}} onChange={() => {}} />)`);
	assert.match(html, /role="radio"[^>]*><span [^>]*class="seg-icon"[^>]*><svg[\s\S]*?<\/svg><\/span><span>An agent<\/span>/);
});

test("sized to its words unless a use asks to fill the row", async () => {
	const { hug, fill } = await render(`
		hug: r(<Segmented label="Security" value="a" options={${OPTS}} onChange={() => {}} />),
		fill: r(<Segmented label="Security" value="a" fill options={${OPTS}} onChange={() => {}} />),
	`);
	assert.doesNotMatch(hug, /class="segmented[^"]*\bfill\b/);
	assert.match(fill, /class="segmented[^"]*\bfill\b/);
});

test("arrows move to the next segment that can be chosen, wrapping; other keys do nothing", () => {
	const opts = [{}, { disabled: true }, {}];
	assert.equal(segmentKey(opts, 0, "ArrowRight"), 2);
	assert.equal(segmentKey(opts, 2, "ArrowRight"), 0);
	assert.equal(segmentKey(opts, 2, "ArrowLeft"), 0);
	assert.equal(segmentKey(opts, 0, "ArrowDown"), 2);
	assert.equal(segmentKey(opts, 0, "End"), 2);
	assert.equal(segmentKey(opts, 2, "Home"), 0);
	assert.equal(segmentKey(opts, 0, "Enter"), null);
	assert.equal(segmentKey(opts, -1, "ArrowRight"), 0);
});

test("a toggle group: the same track, each option pressed or not on its own, each its own tab stop", async () => {
	const { html } = await render(`html: r(<ToggleGroup label="Days" values={["mon", "wed"]} options={[{ value: "mon", label: "Mon" }, { value: "tue", label: "Tue" }, { value: "wed", label: "Wed" }]} onToggle={() => {}} />)`);
	assert.match(html, /role="group"[^>]*aria-label="Days"/);
	assert.match(html, /class="segmented multi"/);
	const buttons = [...html.matchAll(/<button[^>]*>/g)].map((m) => m[0]);
	assert.deepEqual(buttons.map((b) => /aria-pressed="true"/.test(b)), [true, false, true]);
	assert.ok(buttons.every((b) => !/tabindex="-1"/.test(b)));
});
