// The landing page's feature diagrams (site/index.html, every <svg class="dg">) in a real browser, with the site's own
// self-hosted fonts loaded: no label may touch or spill out of its box. For every SVG <text>, the smallest <rect> of the
// same diagram that holds the text's anchor point is its box; the text's getBBox() must keep at least 8 user units clear
// of each of that box's edges. No text may cross the diagram's viewBox. Each panel is shown from its tab and played
// through its own buttons, and each scenario (<g class="sc">) is shown on its own, so text the page writes at run time
// (the audit log's rows, the resize captions) is measured too. Desktop (1440 wide) and phone (390 wide), light and dark.
// Usage (after npm ci in web/): node web/tests/site-diagrams.mjs <site-dir|url> [screenshot-dir]
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { createServer } from "node:http";
import { mkdirSync, readFileSync, statSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";

const CLEAR = 8;
const [target, shots] = process.argv.slice(2);
if (!target) {
	console.error("usage: node web/tests/site-diagrams.mjs <site-dir|url> [screenshot-dir]");
	process.exit(2);
}
if (shots) mkdirSync(shots, { recursive: true });

// A directory is served as is on 127.0.0.1; a missing file is a 404, so the page's live demo (app/) stays out.
let server;
let base = target;
if (!/^https?:\/\//.test(target)) {
	const root = resolve(target);
	const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp", ".woff2": "font/woff2" };
	server = createServer((req, res) => {
		let file = join(root, normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)));
		try {
			if (!file.startsWith(root)) throw new Error("outside");
			if (statSync(file).isDirectory()) file = join(file, "index.html");
			const body = readFileSync(file);
			res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
			res.end(body);
		} catch {
			res.writeHead(404);
			res.end();
		}
	});
	await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
	base = `http://127.0.0.1:${server.address().port}/`;
}

const variants = [
	{ name: "desktop-light", viewport: { width: 1440, height: 900 }, scheme: "light" },
	{ name: "desktop-dark", viewport: { width: 1440, height: 900 }, scheme: "dark" },
	{ name: "phone-light", viewport: { width: 390, height: 844 }, scheme: "light", touch: true },
	{ name: "phone-dark", viewport: { width: 390, height: 844 }, scheme: "dark", touch: true },
];

// In the page: every visible text of one diagram and what is wrong with it.
const measure = (svg, CLEAR) => {
	const inv = svg.getScreenCTM().inverse();
	const toRoot = (el) => inv.multiply(el.getScreenCTM());
	// An element's box in the diagram's units; a clip path's shape takes the matrix of the element it clips.
	const area = (el, m = toRoot(el)) => {
		const b = el.getBBox();
		const ps = [
			[b.x, b.y],
			[b.x + b.width, b.y],
			[b.x, b.y + b.height],
			[b.x + b.width, b.y + b.height],
		].map(([x, y]) => new DOMPoint(x, y).matrixTransform(m));
		return { l: Math.min(...ps.map((p) => p.x)), t: Math.min(...ps.map((p) => p.y)), r: Math.max(...ps.map((p) => p.x)), b: Math.max(...ps.map((p) => p.y)) };
	};
	// Not checkVisibility(): Chromium calls an SVG element inside a display:none group visible.
	const shown = (el) => {
		if (getComputedStyle(el).visibility === "hidden") return false;
		for (let e = el; e && e !== svg.parentElement; e = e.parentElement) if (getComputedStyle(e).display === "none") return false;
		return true;
	};
	const fmt = (n) => Math.round(n * 10) / 10;
	// The diagram's own boxes: not those inside an icon (a nested <svg>), nor a clip path's or mask's shape, which is
	// never drawn (a clip is checked below as a clip).
	const rects = [...svg.querySelectorAll("rect")]
		.filter((r) => r.closest("svg") === svg && !r.closest("clipPath, mask, defs, pattern, symbol") && shown(r))
		.map((r) => area(r))
		.filter((r) => r.r > r.l && r.b > r.t);
	const vb = svg.viewBox.baseVal;
	const out = [];
	for (const t of svg.querySelectorAll("text")) {
		if (!shown(t) || !t.textContent.trim()) continue;
		const tb = area(t);
		const at = new DOMPoint(t.x.baseVal[0]?.value ?? 0, t.y.baseVal[0]?.value ?? 0).matrixTransform(toRoot(t));
		const faults = [];
		const vbEdges = { left: vb.x - tb.l, top: vb.y - tb.t, right: tb.r - (vb.x + vb.width), bottom: tb.b - (vb.y + vb.height) };
		for (const [side, over] of Object.entries(vbEdges)) if (over > 0) faults.push(`crosses the viewBox's ${side} edge by ${fmt(over)} px`);
		// A text inside a clip (the shell's typed command) must not be cut off by it.
		for (let e = t; e && e !== svg; e = e.parentElement) {
			const id = e.getAttribute("clip-path")?.match(/url\(["']?#([^"')]+)/)?.[1];
			const clip = id && svg.querySelector(`clipPath#${CSS.escape(id)}`);
			if (!clip) continue;
			const shapes = [...clip.children].filter((c) => typeof c.getBBox === "function").map((c) => area(c, toRoot(e)));
			if (!shapes.length) continue;
			const c = { l: Math.min(...shapes.map((r) => r.l)), t: Math.min(...shapes.map((r) => r.t)), r: Math.max(...shapes.map((r) => r.r)), b: Math.max(...shapes.map((r) => r.b)) };
			const cut = { left: c.l - tb.l, top: c.t - tb.t, right: tb.r - c.r, bottom: tb.b - c.b };
			for (const [side, over] of Object.entries(cut)) if (over > 0) faults.push(`cut off by its clip path (#${id}) on the ${side} by ${fmt(over)} px`);
		}
		const holders = rects.filter((r) => at.x >= r.l && at.x <= r.r && at.y >= r.t && at.y <= r.b);
		const box = holders.sort((a, b) => (a.r - a.l) * (a.b - a.t) - (b.r - b.l) * (b.b - b.t))[0];
		if (box) {
			const gaps = { left: tb.l - box.l, top: tb.t - box.t, right: box.r - tb.r, bottom: box.b - tb.b };
			const name = `rect x=${fmt(box.l)} y=${fmt(box.t)} w=${fmt(box.r - box.l)} h=${fmt(box.b - box.t)}`;
			for (const [side, gap] of Object.entries(gaps)) {
				if (gap < 0) faults.push(`crosses the ${side} edge of its box (${name}) by ${fmt(-gap)} px`);
				else if (gap < CLEAR) faults.push(`${fmt(gap)} px from the ${side} edge of its box (${name}), ${fmt(CLEAR - gap)} px short of ${CLEAR}`);
			}
		}
		out.push({ text: t.textContent.trim(), font: getComputedStyle(t).fontFamily.split(",")[0].replace(/["']/g, "").trim(), faults });
	}
	return out;
};

const failures = new Map(); // "panel | text | fault" -> variants
let texts = 0;
const record = (variant, panel, results) => {
	for (const r of results) {
		texts++;
		for (const f of r.faults) {
			const k = `${panel} "${r.text}": ${f}`;
			if (!failures.has(k)) failures.set(k, new Set());
			failures.get(k).add(variant);
		}
	}
};

const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const browser = await chromium.launch(launch);
const problems = [];

await Promise.all(
	variants.map(async (v) => {
		const ctx = await browser.newContext({ viewport: v.viewport, colorScheme: v.scheme, reducedMotion: "reduce", hasTouch: !!v.touch, isMobile: !!v.touch, deviceScaleFactor: 2 });
		const page = await ctx.newPage();
		// The live demos (app/) are the web app, not the diagrams: kept out so the check measures only the page.
		await page.route(/\/app\//, (r) => r.abort());
		page.on("pageerror", (e) => problems.push(`${v.name}: page error: ${e.message}`));
		await page.goto(base, { waitUntil: "load" });
		await page.evaluate(() => document.fonts.ready);
		const panels = await page.$$eval(".pn", (els) => els.map((e) => e.id));
		if (panels.length === 0) problems.push(`${v.name}: no feature panels (.pn) on ${base}`);
		for (const id of panels) {
			const pn = page.locator(`#${id}`);
			const svg = pn.locator("svg.dg");
			const look = async () => {
				await page.evaluate(() => document.fonts.ready);
				const results = await svg.evaluate(measure, CLEAR);
				// The text must be set in the fonts the page ships, not a fallback: each face it asks for has loaded.
				const loaded = await page.evaluate(() => [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family.replace(/["']/g, "")));
				for (const r of results) if (!loaded.includes(r.font)) problems.push(`${v.name} ${id} "${r.text}": its font ${r.font} has not loaded`);
				record(v.name, id, results);
			};
			await page.locator(`[role="tab"][aria-controls="${id}"]`).click();
			await pn.waitFor({ state: "visible" });
			// The tour plays on its own first (the audit log's four calls take about 3 s).
			await page.waitForTimeout(3200);
			await look();
			if (shots) await page.locator(`#${id} .dgw`).screenshot({ path: join(shots, `${id}-${v.name}.png`) });
			// Each of its buttons, pressed until it can go no further (the resize steppers) or a few times.
			const acts = await pn.locator(".ctl button[data-act]").evaluateAll((bs) => bs.map((b) => b.dataset.act));
			for (const act of acts) {
				const b = pn.locator(`.ctl button[data-act="${act}"]`);
				for (let i = 0; i < 8 && (await b.isEnabled()); i++) {
					await b.click();
					await page.waitForTimeout(800);
					await look();
					if (!act.endsWith("+") && !act.endsWith("-") && i >= 2) break;
				}
			}
			// Each scenario on its own.
			const scenes = await svg.locator(".sc").evaluateAll((gs) => gs.map((g) => g.dataset.k));
			for (const k of scenes) {
				await svg.evaluate((s, k) => s.querySelectorAll(".sc").forEach((g) => g.classList.toggle("on", g.dataset.k === k)), k);
				await look();
			}
		}
		await ctx.close();
	}),
);
await browser.close();
server?.close();

for (const p of new Set(problems)) console.log(`FAIL ${p}`);
for (const [k, vs] of failures) console.log(`FAIL ${k} [${[...vs].join(", ")}]`);
const n = failures.size + new Set(problems).size;
console.log(n ? `\n${failures.size} label fault(s), ${new Set(problems).size} other problem(s) in the site's diagrams` : `ok: ${texts} label measurements across ${variants.length} views, every label clear of its box by ${CLEAR} px and inside its diagram`);
process.exit(n ? 1 : 0);
