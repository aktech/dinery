// Workflow icons are Lucide icons from a curated set, picked with a search.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

async function load() {
	const out = await build({
		stdin: {
			contents: `import { renderToString } from "preact-render-to-string";\nimport { h } from "preact";\nexport * from "./workflow-icons";\nexport { renderToString, h };`,
			resolveDir: SRC,
			loader: "tsx",
		},
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		logLevel: "silent",
	});
	return import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
}

test("every curated icon draws a Lucide svg, and a name it does not know draws the workflow icon", async () => {
	const m = await load();
	const draw = (name: string) => m.renderToString(m.h(m.WorkflowIcon, { name, size: 16 }));
	assert.ok(m.WORKFLOW_ICONS.length >= 30);
	for (const i of m.WORKFLOW_ICONS) assert.match(draw(i.name), /^<svg[^>]*lucide-/, i.name);
	assert.equal(draw("no-such-icon"), draw("workflow"));
	assert.equal(draw(""), draw("workflow"));
	assert.doesNotMatch(draw("inbox"), /[\u{1F300}-\u{1FAFF}]/u);
});

test("the picker's search matches names and the words people use for them", async () => {
	const m = await load();
	const names = (q: string) => m.findIcons(q).map((i: { name: string }) => i.name);
	assert.ok(names("mail").includes("inbox") && names("mail").includes("mail"), names("mail").join());
	assert.ok(names("Email").includes("inbox"));
	assert.ok(names("pull request").includes("git-pull-request"));
	assert.equal(names("").length, m.WORKFLOW_ICONS.length);
	assert.deepEqual(names("zzzz"), []);
});

test("the picker marks the chosen icon and offers a search", async () => {
	const m = await load();
	const html = m.renderToString(m.h(m.IconPicker, { value: "inbox", onChange: () => {} }));
	assert.match(html, /type="search"/);
	assert.equal((html.match(/aria-pressed="true"/g) ?? []).length, 1);
	assert.match(html, /aria-label="inbox"[^>]*aria-pressed="true"|aria-pressed="true"[^>]*aria-label="inbox"/);
});
