// Agent state marks on the demo data (?demo=agents), desktop and phone: the group counts, the rows' status and the
// filter tabs all draw a state with the one shared mark (.glyph), each state has its own shape (so it reads without
// colour), and no state mark animates endlessly (a spinner reads as "taking forever").
// Usage: node state-marks.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const [w, h] of [
	[1440, 900],
	[390, 844],
]) {
	const at = `${w}px`;
	const p = await browser.newPage({ viewport: { width: w, height: h } });
	await p.addInitScript(() => localStorage.setItem("dine.agents.byRepo", "1"));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".ag-row-btn").first().waitFor();
	const seen = await p.evaluate(() => {
		const places = { counts: ".repo-counts > span", rows: ".ag-row-btn .c-status", tabs: ".segmented.pills button" };
		const out = {};
		for (const [k, sel] of Object.entries(places)) {
			const els = [...document.querySelectorAll(sel)].filter((e) => !/^All\b/.test(e.textContent.trim()));
			out[k] = { n: els.length, marked: els.filter((e) => e.querySelector("svg.glyph")).length };
		}
		// Each tone's drawing, wherever it shows; a tone drawn two ways is not one set.
		const shapes = {};
		for (const g of document.querySelectorAll("svg.glyph")) {
			const tone = [...g.classList].find((c) => c !== "glyph" && c !== "changed");
			(shapes[tone] ??= new Set()).add(g.innerHTML);
		}
		const spinning = [...document.querySelectorAll(".ag-table *, .segmented.pills *")].filter((e) => e.classList.contains("spinner") || e.getAnimations().some((a) => a.effect?.getTiming().iterations === Infinity)).length;
		return { out, shapes: Object.fromEntries(Object.entries(shapes).map(([k, v]) => [k, [...v]])), spinning };
	});
	for (const [k, v] of Object.entries(seen.out)) if (v.n) check(v.marked === v.n, `${at}: every ${k} state shows the shared mark (${v.marked} of ${v.n})`);
	check(seen.out.counts.n > 0 && seen.out.rows.n > 0, `${at}: group counts and rows are on the page`);
	for (const [tone, drawn] of Object.entries(seen.shapes)) check(drawn.length === 1, `${at}: ${tone} is drawn one way everywhere`);
	const drawings = Object.values(seen.shapes).map((d) => d[0]);
	check(new Set(drawings).size === drawings.length, `${at}: each state has its own shape (${Object.keys(seen.shapes).join(", ")})`);
	check(["needs", "working", "idle", "done"].every((t) => t in seen.shapes), `${at}: needs you, working, idle and stopped all show`);
	check(seen.spinning === 0, `${at}: no state mark spins or loops (${seen.spinning})`);
	await p.close();
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
