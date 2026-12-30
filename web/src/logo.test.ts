// The logo every screen shows: the fleet mark left of the "dinery" wordmark, as one lockup.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

async function render(jsx: string): Promise<string> {
	const out = await build({
		stdin: { contents: `import { renderToString } from "preact-render-to-string";\nimport { Logo, Mark } from "./ui";\nexport default renderToString(${jsx});`, resolveDir: SRC, loader: "tsx" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		logLevel: "silent",
	});
	return (await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`)).default;
}

test("the logo is the mark, then the wordmark, named dinery once", async () => {
	const html = await render("<Logo height={24} />");
	assert.equal(html.match(/aria-label="dinery"/g)?.length, 1);
	const svgs = [...html.matchAll(/<svg\b[^>]*class="([^"]+)"/g)].map((m) => m[1]);
	assert.deepEqual(svgs, ["brand-mark-art", "brand-word"]);
});

test("the mark is as tall as the wordmark's d at every size", async () => {
	for (const height of [22, 34]) {
		const html = await render(`<Logo height={${height}} />`);
		const mark = /<svg\b[^>]*class="brand-mark-art"[^>]*>/.exec(html)?.[0] ?? "";
		const word = /<svg\b[^>]*class="brand-word"[^>]*>/.exec(html)?.[0] ?? "";
		// The stack spans the d's height (760 of the letters' 786 units) whatever the size.
		const markH = Number(/height="([\d.]+)"/.exec(mark)?.[1]);
		const wordH = Number(/height="([\d.]+)"/.exec(word)?.[1]);
		assert.ok(markH > 0 && wordH > 0);
		assert.equal(Math.round((markH / height) * 1000), Math.round((64 / 62) * (760 / 786) * 1000));
	}
});

test("the app's mark on its own is the icon: the fleet on its dark tile, its cursors the light Ink blue", async () => {
	const html = await render("<Mark size={56} />");
	assert.match(html, /width="56"/);
	assert.match(html, /fill="#0B0B0C"/i);
	assert.match(html, /fill="#8FB3E8"/i);
	assert.doesNotMatch(html, /#FF6B3D/i);
});

test("the logo's cursors are Ink blue at full, 55% and 28%", async () => {
	const html = await render("<Logo height={24} />");
	const attr = (tag: string, name: string) => new RegExp(`\\s${name}="([^"]+)"`).exec(tag)?.[1];
	const cursors = [...html.matchAll(/<path\b[^>]*class="mk-[^>]*>/g)].map(([tag]) => [attr(tag, "class")?.slice(3), attr(tag, "fill")?.toUpperCase(), attr(tag, "fill-opacity") ?? "1"]);
	assert.deepEqual(cursors, [
		["back", "#1D3A6B", "0.28"],
		["mid", "#1D3A6B", "0.55"],
		["front", "#1D3A6B", "1"],
	]);
});
