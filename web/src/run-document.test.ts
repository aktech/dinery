import { test } from "node:test";
import assert from "node:assert/strict";
import { runDocument } from "./run-document.ts";
import { renderMarkdown } from "./markdown.ts";
import { withDiagrams } from "./diagrams.ts";

test("a downloaded run is one page that names the run, escapes its facts and runs no script", () => {
	const html = runDocument({ title: "Nightly <tests>", facts: [["Status", "Done"], ["Repositories", 'a & "b"']], body: renderMarkdown("# Hi\n\n<script>x()</script>") });
	assert.match(html, /^<!doctype html>/);
	assert.match(html, /<title>Nightly &lt;tests&gt;<\/title>/);
	assert.match(html, /<dd>a &amp; &quot;b&quot;<\/dd>/);
	assert.match(html, /<h1>Hi<\/h1>/);
	assert.match(html, /<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src https: data:">/);
	assert.doesNotMatch(html, /<script/i);
	assert.doesNotMatch(html, /<link /);
});

test("a downloaded document keeps its diagrams as the images drawn in the page, on their light panel", async () => {
	const body = await withDiagrams(renderMarkdown("```mermaid\nflowchart LR\n  a --> b\n```"), async () => '<svg xmlns="http://www.w3.org/2000/svg"/>');
	const html = runDocument({ title: "Report", facts: [], body });
	assert.match(html, /<figure class="diagram"><img src="data:image\/svg\+xml;base64,/);
	assert.match(html, /\.diagram \{[^}]*background: #F5F3FF;/);
});
