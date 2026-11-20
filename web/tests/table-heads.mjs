// Every table's header row on the demo data (?demo=agents), at widths either side of each layout break: each visible
// heading sits inside its header row, no two headings overlap, and (agents table) each heading starts where its column's
// cells start in the rows below, and no heading is wider than its column. The agents table is checked grouped by repository and as one list.
// Usage: node table-heads.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { settings } from "./settings-nav.mjs";

const [base] = process.argv.slice(2);
const WIDTHS = [390, 600, 760, 761, 899, 900, 959, 960, 1024, 1199, 1200, 1440];
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const tables = [
	{ name: "agents grouped", byRepo: "1", open: async () => {} },
	{ name: "agents one list", byRepo: "0", open: async () => {} },
	{ name: "workflows", open: (p) => go(p, { name: "workflows" }) },
	{ name: "schedules", open: (p) => go(p, { name: "schedules" }) },
	{ name: "artifacts", open: (p) => go(p, { name: "artifacts" }) },
	{ name: "credentials", open: (p) => settings(p, "credentials") },
	{ name: "machines", open: (p) => settings(p, "machines") },
	{ name: "browser profiles", open: (p) => settings(p, "browser-profiles") },
];

// Each visible header row and its headings' boxes, plus the first row's cells for the agents table.
const measure = (p) =>
	p.evaluate(() => {
		const shown = (el) => {
			const r = el.getBoundingClientRect();
			return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
		};
		const box = (el) => {
			const r = el.getBoundingClientRect();
			return { l: Math.round(r.left), r: Math.round(r.right), t: Math.round(r.top), b: Math.round(r.bottom), text: el.textContent.trim(), spill: el.scrollWidth > el.clientWidth + 1 };
		};
		return [...document.querySelectorAll(".tbl-head, [role=row]:has(> [role=columnheader]), thead tr")].filter(shown).map((head) => {
			const cells = [...head.children].filter(shown).map(box);
			const row = head.closest(".ag-table")?.querySelector(".ag-row-btn");
			return { head: box(head), cells, row: row ? [...row.children].filter(shown).map(box) : null };
		});
	});

const overlap = (a, b) => a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b;
const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const w of WIDTHS) {
	for (const t of tables) {
		const p = await browser.newPage({ viewport: { width: w, height: 900 } });
		if (t.byRepo) await p.addInitScript((v) => localStorage.setItem("dine.agents.byRepo", v), t.byRepo);
		await p.goto(`${base}/?demo=agents`);
		await p.locator(".ag-row-btn").first().waitFor();
		await t.open(p);
		await p.waitForTimeout(300);
		const at = `${t.name} at ${w}px`;
		for (const { head, cells, row } of await measure(p)) {
			for (const c of cells) check(c.l >= head.l && c.r <= head.r && c.t >= head.t && c.b <= head.b, `${at}: "${c.text}" is inside the header row`);
			for (const c of cells) check(!c.spill, `${at}: "${c.text}" fits its column`);
			const hit = cells.flatMap((a, i) => cells.slice(i + 1).filter((b) => overlap(a, b)).map((b) => `"${a.text}" and "${b.text}"`));
			check(hit.length === 0, `${at}: no headings overlap${hit.length ? ` (${hit.join(", ")})` : ""}`);
			if (row) {
				// The row's cells sit after the 52px box column the header leaves empty.
				const lefts = row.map((c) => c.l);
				const off = cells.filter((c) => !lefts.some((l) => Math.abs(l - c.l) <= 1)).map((c) => c.text);
				check(off.length === 0, `${at}: each heading starts on its column${off.length ? ` (off: ${off.join(", ")})` : ""}`);
				check(row.length === cells.length, `${at}: the rows show as many columns as the header (${row.length} vs ${cells.length})`);
			}
		}
		await p.close();
	}
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
