// A document's images in a real browser: an SVG that tries to run script
// (a <script>, an onload handler, a javascript: link, an image it loads) is
// shown, and nothing in it runs or loads, in every way the app shows one:
// a Markdown document's own image from the address dined serves it at, an
// HTML document's marked image (withFiles), an inline data:image/svg+xml,
// and the image opened on its own. The address answers with dined's own
// policy (FILE_CSP, read from crates/dine-proto/src/artifacts.rs) and
// nosniff. A control serves the same SVG with no policy and opens it: its
// script reaches the server, so a pass is not a harness that cannot see
// script run. No <svg> ever lands in the app's page.
// Usage (from web/, after npm ci): node tests/artifact-images.mjs <screenshot-dir>
// with playwright importable, or PLAYWRIGHT=<path to playwright-core's
// index.mjs>; CHROMIUM=<path> to use a browser playwright did not download.
import * as esbuild from "esbuild";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const { chromium } = await import(process.env.PLAYWRIGHT ?? "playwright");
const [shots = "."] = process.argv.slice(2);
mkdirSync(shots, { recursive: true });
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const FILE_CSP = readFileSync("../crates/dine-proto/src/artifacts.rs", "utf8").match(/pub const FILE_CSP: &str = "([^"]+)";/)[1];
const APP_CSP = readFileSync("public/index.html", "utf8").match(/http-equiv="Content-Security-Policy" content="([^"]+)"/)[1];

// Everything it might run or load calls home to /pwned.
const EVIL = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="160" height="80" onload="fetch('/pwned?onload');top.__pwned='onload'">
<script>fetch('/pwned?script');try{top.__pwned='script'}catch(e){}</script>
<a href="javascript:fetch('/pwned?href');top.__pwned='href'" xlink:href="javascript:fetch('/pwned?xlink')"><rect width="160" height="80" fill="#4338CA"/></a>
<image href="/pwned?image" width="4" height="4"/>
<foreignObject width="160" height="80"><div xmlns="http://www.w3.org/1999/xhtml"><img src="/pwned?fo" onerror="fetch('/pwned?fo-onerror')"/></div></foreignObject>
</svg>`;
const B64 = Buffer.from(EVIL).toString("base64");

const out = mkdtempSync(join(tmpdir(), "dine-artifact-images-"));
await esbuild.build({
	stdin: {
		contents: `
			import { renderMarkdown } from "./markdown";
			import { withFiles } from "./artifact-files";
			import "./styles.css";
			import "./run-page.css";
			window.show = (kind, text, files) => {
				const urls = new Map(Object.entries(files));
				const html = kind === "html" ? withFiles(text, urls) : renderMarkdown(text, { files: urls });
				document.getElementById("app").innerHTML = '<article class="run-answer artifact-body">' + html + "</article>";
				return html;
			};
		`,
		resolveDir: resolve("src"),
		loader: "tsx",
	},
	bundle: true,
	format: "esm",
	outdir: out,
	entryNames: "harness",
	loader: { ".woff2": "file", ".woff": "file" },
	logLevel: "error",
});
const harness = readdirSync(out).find((f) => f === "harness.js");
const css = readdirSync(out).find((f) => f === "harness.css");
writeFileSync(join(out, "index.html"), `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${APP_CSP}"><link rel="stylesheet" href="/${css}"></head><body><div id="app"></div><script type="module" src="/${harness}"></script></body></html>`);

const hits = [];
const server = createServer((req, res) => {
	const url = new URL(req.url, "http://x");
	if (url.pathname === "/pwned") {
		hits.push(url.search);
		return res.writeHead(204).end();
	}
	// As dined answers an image (crates/dine/src/artifact_http.rs).
	if (url.pathname.startsWith("/ws/artifacts/")) {
		res.writeHead(200, { "content-type": "image/svg+xml", "content-security-policy": FILE_CSP, "x-content-type-options": "nosniff", "cross-origin-resource-policy": "same-origin" });
		return res.end(EVIL);
	}
	// The control: the same SVG with no policy at all.
	if (url.pathname === "/control.svg") {
		res.writeHead(200, { "content-type": "image/svg+xml" });
		return res.end(EVIL);
	}
	try {
		const body = readFileSync(join(out, url.pathname === "/" ? "index.html" : url.pathname));
		res.writeHead(200, { "content-type": url.pathname.endsWith(".js") ? "text/javascript" : url.pathname.endsWith(".css") ? "text/css" : "text/html; charset=utf-8" });
		res.end(body);
	} catch {
		res.writeHead(404).end();
	}
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;
const fileAt = `${base}/ws/artifacts/0123456789abcdef/img/flow.svg?machine=m1`;

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const page = await browser.newPage();
const settle = () => page.waitForTimeout(800);

// The control first: with no policy, opening the SVG runs its script.
await page.goto(`${base}/control.svg`);
await settle();
check(hits.some((h) => h === "?script" || h === "?onload"), `the control SVG's script reaches the server when nothing stops it (${hits.join(" ")})`);
hits.length = 0;

const cases = [
	["markdown", "A document's own SVG:\n\n![flow](img/flow.svg)", { "img/flow.svg": fileAt }],
	["markdown", `An inline SVG:\n\n![inline](data:image/svg+xml;base64,${B64}) and [a link to it](data:image/svg+xml;base64,${B64})`, {}],
	["html", '<p>Marked by dined:</p><img src="https://dine-file.invalid/img/flow.svg" alt="flow">', { "img/flow.svg": fileAt }],
];
for (const [kind, text, files] of cases) {
	await page.goto(base);
	await page.waitForFunction(() => typeof window.show === "function");
	const html = await page.evaluate(([k, t, f]) => window.show(k, t, f), [kind, text, files]);
	await page.waitForFunction(() => [...document.querySelectorAll("#app img")].every((i) => i.complete));
	const shown = await page.evaluate(() => [...document.querySelectorAll("#app img")].map((i) => ({ src: i.src.slice(0, 40), w: i.naturalWidth })));
	check(shown.length > 0 && shown.every((i) => i.w === 160), `${kind}: the SVG is shown as an image (${JSON.stringify(shown)})`);
	for (const img of await page.$$("#app img")) await img.click({ force: true });
	for (const a of await page.$$("#app a")) await a.click({ force: true }).catch(() => {});
	await settle();
	check(!html.includes("<svg"), `${kind}: no SVG markup in the page's HTML`);
	check((await page.evaluate(() => document.querySelectorAll("svg").length)) === 0, `${kind}: no <svg> element in the page`);
	check((await page.evaluate(() => window.__pwned)) === undefined, `${kind}: nothing in it ran in the page`);
	check(hits.length === 0, `${kind}: nothing in it ran or loaded (${hits.join(" ")})`);
	await page.screenshot({ path: join(shots, `artifact-images-${kind}-${cases.indexOf(cases.find((c) => c[1] === text))}.png`) });
	hits.length = 0;
}

// The image opened on its own, at the address dined serves it at.
const errors = [];
page.on("console", (m) => errors.push(m.text()));
const r = await page.goto(fileAt);
await settle();
check(r.headers()["content-security-policy"] === FILE_CSP && r.headers()["x-content-type-options"] === "nosniff", "the image's address carries dined's policy and nosniff");
await page.mouse.click(80, 40);
await settle();
check(hits.length === 0, `opened on its own, nothing in it runs or loads (${hits.join(" ")})`);
check((await page.evaluate(() => origin)) === "null", "opened on its own, it has an origin of its own (sandbox), not the app's");

await browser.close();
server.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
