// A button draws at most one icon. The button components own it (the `icon`
// prop, swapped for a spinner while busy or a warning while a confirm is
// armed), so no call site can add a second one as a child.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

/** Renders the JSX in `body` to HTML strings, with the app's own components. */
async function render(body: string): Promise<Record<string, string>> {
	const out = await build({
		stdin: {
			contents: `import { renderToString as r } from "preact-render-to-string";\nimport { Icon, Button } from "./ui";\nimport { ConfirmButton } from "./confirm";\nexport default {${body}};`,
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
	const mod = await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
	return mod.default;
}

const icons = (html: string) => (html.match(/<svg\b/g) ?? []).length;

test("Button and ConfirmButton draw exactly one icon", async () => {
	const html = await render(`
		button: r(<Button icon={Icon.play}>Run now</Button>),
		confirm: r(<ConfirmButton icon={Icon.trash} label="Delete nightly" confirm="Delete?" onConfirm={() => {}}>Delete</ConfirmButton>),
		iconOnly: r(<ConfirmButton icon={Icon.trash} label="Delete sandbox" confirm="Delete?" onConfirm={() => {}} />),
	`);
	for (const [name, h] of Object.entries(html)) assert.equal(icons(h), 1, `${name}: ${h}`);
	assert.match(html.button, /class="btn"/);
	assert.match(html.confirm, /Delete<\/button>$/);
});

test("a busy Button shows the spinner in place of its icon", async () => {
	const { busy, plain } = await render(`
		busy: r(<Button icon={Icon.save} busy>Store</Button>),
		plain: r(<Button busy>Resize</Button>),
	`);
	assert.equal(icons(busy), 0, busy);
	for (const h of [busy, plain]) assert.equal((h.match(/class="spinner"/g) ?? []).length, 1, h);
});

test("a Button that cannot run says why: it stays focusable, names the reason, and is marked unavailable", async () => {
	const { why } = await render(`
		why: r(<Button icon={Icon.play} why="Needs a Google credential">Run now</Button>),
	`);
	assert.match(why, /aria-disabled="true"/);
	assert.match(why, /title="Needs a Google credential"/);
	assert.doesNotMatch(why, /\sdisabled(=|\s|>)/);
});

/** Every .tsx file under src, with its text. */
function sources(dir = SRC): [string, string][] {
	return readdirSync(dir, { withFileTypes: true }).flatMap((e): [string, string][] => {
		const p = `${dir}${e.name}`;
		if (e.isDirectory()) return sources(`${p}/`);
		return e.name.endsWith(".tsx") ? [[p.slice(SRC.length), readFileSync(p, "utf8")]] : [];
	});
}

const at = (text: string, i: number) => text.slice(0, i).split("\n").length;

test("every .btn is drawn by Button, ConfirmButton or ButtonLink", () => {
	// The `btn` class token (not icon-btn, file-btn...) in any class attribute.
	const btn = /class=(?:"[^"]*|\{`[^`]*|\{[^}]*["'`])(?<![\w-])btn(?![\w-])/g;
	const bad: string[] = [];
	for (const [file, text] of sources()) {
		if (file === "ui.tsx") continue; // where the button components live
		for (const m of text.matchAll(btn)) bad.push(`${file}:${at(text, m.index)}`);
	}
	assert.deepEqual(bad, [], "use <Button>, <ConfirmButton> or <ButtonLink> with an icon prop");
});

test("no button component is handed an icon or spinner as a child", () => {
	// An opening tag (skipping the > of arrows), then its children up to the close; self-closing tags have none.
	const el = /<(Button|ConfirmButton|ButtonLink)\b(?:[^>]|=>)*?(\/?)(?<!=)>(?:([\s\S]*?)<\/\1>)?/g;
	const icon = /<Icon\.|\bIcon\.\w+\(|<\w*(?:Mark|Icon|Glyph|Tile)\b|class="spinner"/;
	const bad: string[] = [];
	for (const [file, text] of sources()) for (const m of text.matchAll(el)) if (!m[2] && icon.test(m[3] ?? "")) bad.push(`${file}:${at(text, m.index)}`);
	assert.deepEqual(bad, [], "pass the icon as the `icon` prop");
});
