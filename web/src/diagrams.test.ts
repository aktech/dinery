import { test } from "node:test";
import assert from "node:assert/strict";
import { styledSvg, withDiagrams } from "./diagrams.ts";
import { renderMarkdown } from "./markdown.ts";

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><g/></svg>';

/** The SVG an <img> in `html` shows, decoded from its data: address. */
function shownSvg(html: string): string {
	const m = html.match(/<img src="data:image\/svg\+xml;base64,([A-Za-z0-9+/=]+)"/);
	assert.ok(m, `no SVG image in ${html}`);
	return new TextDecoder().decode(Uint8Array.from(atob(m[1]), (c) => c.charCodeAt(0)));
}

test("a mermaid block is drawn from its source, without its front matter, and shown only as an image", async () => {
	const seen: string[] = [];
	const html = await withDiagrams(renderMarkdown('Intro\n\n```mermaid\n---\nconfig:\n  look: classic\n---\nflowchart LR\n  a["<b>A</b> & b"] --> c\n```\n\nAfter'), async (src) => (seen.push(src), SVG));
	assert.deepEqual(seen, ['flowchart LR\n  a["<b>A</b> & b"] --> c\n']);
	assert.doesNotMatch(html, /<svg/);
	assert.doesNotMatch(html, /language-mermaid/);
	assert.match(shownSvg(html), /<g\/>/);
	assert.match(html, /<p>Intro<\/p>[\s\S]*<img [\s\S]*<p>After<\/p>/);
});

test("a drawing carries the app's variable sans inside it, every weight from one file, and bold label text in dark red", () => {
	const svg = styledSvg('<svg xmlns="http://www.w3.org/2000/svg" id="d"><style>#d{fill:red}</style><g/></svg>', new Uint8Array([1, 2, 3]));
	const style = svg.match(/^<svg [^>]*><style>([\s\S]*?)<\/style><style>#d/);
	assert.ok(style, svg);
	const faces = [...style[1].matchAll(/@font-face\{font-family:"Google Sans";font-weight:(\d+ \d+);src:url\(data:font\/woff2;base64,([^)]+)\) format\("woff2"\)\}/g)].map((m) => [m[1], m[2]]);
	assert.deepEqual(faces, [["400 600", btoa("\x01\x02\x03")]]);
	assert.match(style[1], /b\{color:#7F1D1D;font-weight:500\}/);
});

test("a diagram that cannot be drawn shows its source and why, while the others still draw", async () => {
	const html = await withDiagrams(renderMarkdown("```mermaid\nflowchart LR\n  a --> <b>\n```\n\n```mermaid\nflowchart LR\n  ok\n```"), async (src) => {
		if (src.includes("<b>")) throw new Error("Parse error on line 2: <oops>");
		return SVG;
	});
	assert.match(html, /<pre><code class="language-mermaid">flowchart LR\n  a --&gt; &lt;b&gt;\n<\/code><\/pre>/);
	assert.match(html, /<p class="diagram-error">This diagram could not be drawn: Parse error on line 2: &lt;oops&gt;<\/p>/);
	assert.equal(html.match(/<img /g)?.length, 1);
});
