// Every service mark side by side on its tile, light and dark, from the demo
// data (?demo=agents): each distinct tile on Settings > Credentials and
// Connectors is copied into one sheet and screenshotted. Each mark is then
// rasterised alone and the box of its painted pixels (strokes included) is
// measured against its tile: every mark must cover a similar share of the
// tile as the well-sized ones (Claude, Grafana, GitHub), sit centred in it,
// and be a mark, not a filled box with a small logo inside.
// Usage: node logos.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { settings } from "./settings-nav.mjs";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
// The share of the tile a mark covers, calibrated on Claude, Grafana and
// GitHub (0.56 of a 32px tile, both ways): its longer side, with room for a
// wide mark (Cloudflare's cloud) to reach further, and the square root of its
// box's area, so a wide, short mark is not counted as large.
const SIDE = [0.5, 0.72];
const AREA = 0.42;
// The share of its box a mark may paint solid: above this it is a filled
// square, which reads as a box inside the tile, not a logo (AWS's old dark
// tile).
const SOLID = 0.85;
// How far a mark's centre may sit from its tile's centre, in px.
const OFF = 1.5;

/** Every distinct tile on the page, by kind: its markup, once. */
const collect = (p) =>
	p.evaluate(() => {
		const tiles = {};
		for (const t of document.querySelectorAll(".cred-icon")) {
			const kind = [...t.classList].find((c) => c.startsWith("cred-") && c !== "cred-icon")?.slice(5);
			if (kind && !tiles[kind] && t.querySelector("svg")) tiles[kind] = t.outerHTML;
		}
		return tiles;
	});

/** Lays the tiles out in one sheet over the page (so the app's CSS and theme apply) and measures each mark. */
const sheet = (p, tiles) =>
	p.evaluate(async (tiles) => {
		const s = document.createElement("div");
		s.id = "logo-sheet";
		s.style.cssText = "position:fixed;top:0;left:0;z-index:99999;background:var(--surface);padding:24px;display:grid;grid-template-columns:repeat(6,96px);gap:16px";
		for (const [kind, html] of Object.entries(tiles)) {
			const cell = document.createElement("div");
			cell.style.cssText = "display:flex;flex-direction:column;align-items:center;gap:8px;font:12px/1 sans-serif;color:var(--ink-2)";
			cell.innerHTML = `${html}<span>${kind}</span>`;
			cell.dataset.kind = kind;
			s.append(cell);
		}
		document.body.append(s);
		const R = 8; // raster scale
		const out = [];
		for (const cell of s.children) {
			const tile = cell.querySelector(".cred-icon");
			const svg = tile.querySelector("svg");
			const tb = tile.getBoundingClientRect();
			const sb = svg.getBoundingClientRect();
			const c = svg.cloneNode(true);
			c.setAttribute("xmlns", "http://www.w3.org/2000/svg");
			c.setAttribute("width", sb.width * R);
			c.setAttribute("height", sb.height * R);
			c.setAttribute("color", getComputedStyle(svg).color);
			// A Lucide icon's stroke comes from its attributes; nothing else from the page's CSS reaches a mark.
			const img = new Image();
			img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(c))}`;
			await img.decode();
			const cv = document.createElement("canvas");
			cv.width = Math.ceil(sb.width * R);
			cv.height = Math.ceil(sb.height * R);
			const g = cv.getContext("2d");
			g.drawImage(img, 0, 0);
			const d = g.getImageData(0, 0, cv.width, cv.height).data;
			let x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1, n = 0;
			for (let y = 0; y < cv.height; y++)
				for (let x = 0; x < cv.width; x++)
					if (d[(y * cv.width + x) * 4 + 3] > 40) {
						n++;
						if (x < x0) x0 = x;
						if (x > x1) x1 = x;
						if (y < y0) y0 = y;
						if (y > y1) y1 = y;
					}
			const w = (x1 - x0 + 1) / R, h = (y1 - y0 + 1) / R;
			const cx = sb.left + (x0 + x1 + 1) / 2 / R, cy = sb.top + (y0 + y1 + 1) / 2 / R;
			out.push({ kind: cell.dataset.kind, tile: tb.width, side: Math.max(w, h) / tb.width, area: Math.sqrt(w * h) / tb.width, solid: n / ((x1 - x0 + 1) * (y1 - y0 + 1)), dx: cx - (tb.left + tb.width / 2), dy: cy - (tb.top + tb.height / 2) });
		}
		return out;
	}, tiles);

const failures = [];
const browser = await chromium.launch(launch);
for (const scheme of ["light", "dark"]) {
	const page = await (await browser.newContext({ viewport: { width: 900, height: 700 }, colorScheme: scheme, deviceScaleFactor: 2 })).newPage();
	const tiles = {};
	for (const section of ["credentials", "connectors"]) {
		await page.goto(`${base}/?demo=agents`);
		await page.waitForLoadState("networkidle");
		await settings(page, section);
		await page.waitForTimeout(600);
		for (const [k, v] of Object.entries(await collect(page))) tiles[k] ??= v;
	}
	const marks = await sheet(page, tiles);
	await page.locator("#logo-sheet").screenshot({ path: `${out}/logos-${scheme}.png` });
	for (const m of marks) {
		const line = `${scheme} ${m.kind}: side ${m.side.toFixed(2)}, area ${m.area.toFixed(2)} of the tile, ${(m.solid * 100).toFixed(0)}% solid, centre off by ${m.dx.toFixed(1)},${m.dy.toFixed(1)}px`;
		console.log(line);
		const sized = m.side >= SIDE[0] && m.side <= SIDE[1] && m.area >= AREA && m.solid <= SOLID;
		if (!sized || Math.abs(m.dx) > OFF || Math.abs(m.dy) > OFF) failures.push(line);
	}
	await page.context().close();
}
await browser.close();
if (failures.length) {
	console.error(`marks out of size, solid or off centre (side ${SIDE.join(" to ")}, area at least ${AREA}, at most ${SOLID * 100}% solid, centre within ${OFF}px):\n${failures.join("\n")}`);
	process.exit(1);
}
console.log("every mark is sized and centred like the others");
