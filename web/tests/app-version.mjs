// An open tab follows the build its origin serves (src/app-version.ts). A copy
// of web/dist is served from a scratch directory; a "new build" is that copy's
// index.html pointing at renamed files. A dined's report is the app's own
// "dine:build" event, which dine.ts sends when a machine connects.
// Checks: the same bundle reported changes nothing; another bundle never
// reloads the tab but offers it in a bar that can be dismissed; Reload in the
// bar, or the next move to another screen, loads it.
// Usage: node app-version.mjs <dist-dir>   (CHROMIUM=/path/to/chromium optional)
import { chromium } from "playwright";
import { cpSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";

const [dist] = process.argv.slice(2);
const root = mkdtempSync(join(tmpdir(), "dine-version-"));
cpSync(dist, root, { recursive: true });
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const server = createServer((req, res) => {
	let path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
	if (!extname(path)) path = "/index.html";
	try {
		const body = readFileSync(join(root, path));
		res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream", "cache-control": path.startsWith("/assets/") ? "public, max-age=31536000, immutable" : "no-cache" });
		res.end(body);
	} catch {
		res.writeHead(404).end();
	}
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));
const base = `http://127.0.0.1:${server.address().port}`;

let n = 0;
/** Publishes another build: the same files under new names, and the page pointing at them. Returns its bundle. */
function publish() {
	n++;
	let page = readFileSync(join(root, "index.html"), "utf8");
	for (const [, name, hash, ext] of page.matchAll(/\/assets\/((?:app|theme)-([A-Za-z0-9]+))\.(js|css)/g)) {
		const next = `${hash.replace(/N\d+$/, "")}N${n}`;
		cpSync(join(root, "assets", `${name}.${ext}`), join(root, "assets", `${name.replace(hash, next)}.${ext}`));
		page = page.replace(`/assets/${name}.${ext}`, `/assets/${name.replace(hash, next)}.${ext}`);
	}
	writeFileSync(join(root, "index.html"), page);
	return [...page.matchAll(/\/assets\/(?:app|theme)-([A-Za-z0-9]+)\.(?:js|css)/g)].map((m) => m[1]).sort().join(".");
}

const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
page.on("pageerror", (e) => check(false, `page error: ${e.message}`));
const open = async () => {
	await page.locator("[data-agent]").first().waitFor({ timeout: 30_000 });
	await page.evaluate(() => (window.__same = true));
};
const report = (web) => page.evaluate((web) => dispatchEvent(new CustomEvent("dine:build", { detail: { commit: "c", serial: 1, version: "0", web } })), web);
const same = () => page.evaluate(() => window.__same === true);
const loaded = () => page.evaluate(() => document.querySelector("script[type=module]").getAttribute("src"));

await page.goto(`${base}/?demo=agents`);
await open();
const current = await page.evaluate(() => [...document.querySelectorAll("script[src], link[rel=stylesheet]")].map((e) => /\/assets\/(?:app|theme)-([A-Za-z0-9]+)\./.exec(e.getAttribute("src") ?? e.getAttribute("href"))?.[1]).filter(Boolean).sort().join("."));
await report(current);
await page.waitForTimeout(1000);
check(await same(), "a dined on this page's bundle leaves the tab alone");

// dined reports a newer bundle, but the origin still serves this one: nothing happens.
await report("SOMETHING.ELSE");
await page.waitForTimeout(1000);
check(await same(), "a newer dined with the origin still on this build leaves the tab alone");

// The origin serves a new build: the tab stays as it is and a bar offers it.
const before = await loaded();
await report(publish());
await page.locator(".update-bar").waitFor({ timeout: 10_000 }).catch(() => {});
await page.waitForTimeout(1000);
check(await same(), "another bundle served never reloads the tab on its own");
check(await page.locator(".update-bar").isVisible(), "a bar offers the new version");
await page.locator(".update-bar button[aria-label=Dismiss]").click();
check((await page.locator(".update-bar").count()) === 0, "Dismiss hides the bar");
check(await same(), "Dismiss leaves the tab as it is");

// The next move to another screen loads the new build, at that screen.
await page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "new" }, replace: false } })));
await page.waitForFunction(() => window.__same !== true, null, { timeout: 10_000 }).catch(() => {});
check(!(await same()) && (await loaded()) !== before && new URL(page.url()).pathname === "/new", "the next screen is a full load of the new build");

// Reload in the bar loads it.
await page.goto(`${base}/?demo=agents`);
await open();
await report(publish());
await page.locator(".update-bar").waitFor({ timeout: 10_000 }).catch(() => {});
await page.locator(".update-bar button", { hasText: "Reload" }).click();
await page.waitForFunction(() => window.__same !== true, null, { timeout: 10_000 }).catch(() => {});
check(!(await same()), "Reload in the bar loads the new version");

await browser.close();
server.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
