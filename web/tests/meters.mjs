// Every meter in the app is the one shared component (meter.tsx), on the demo data (?demo=agents) at desktop and
// phone widths: the Hosts cards, the sidebar's fleet card, the agents list's memory, a host's usage panel and an
// agent's vitals (desktop only: a phone's agent page shows none). Each is 6px tall and fully rounded, a small value still shows as a short bar (not a dot), and no
// page draws a bar of its own.
// Usage: node meters.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const PAGES = [
	{ name: "Hosts", open: (p) => go(p, { name: "hosts" }), want: ".host-card .meter" },
	{ name: "agents list", open: async () => {}, want: ".c-vitals .meter", desktop: true },
	{ name: "sidebar fleet card", open: async () => {}, want: ".fleet-card .meter", desktop: true },
	{
		name: "a host's usage",
		open: async (p) => {
			await go(p, { name: "hosts" });
			await p.locator(".host-card-btn").first().click();
		},
		want: ".host-usage .meter",
	},
	{
		name: "an agent's vitals",
		open: async (p) => {
			await p.locator(".ag-row-btn:has(.c-vitals .meter)").first().click();
			await p.locator(".vt-rb").first().waitFor();
		},
		want: ".vt-rb .meter",
		// A phone's agent page has no vitals readout.
		desktop: true,
	},
];

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const w of [1440, 390]) {
	for (const page of PAGES) {
		if (page.desktop && w < 761) continue;
		const at = `${page.name} at ${w}px`;
		const p = await browser.newPage({ viewport: { width: w, height: 900 } });
		await p.goto(`${base}/?demo=agents`);
		await p.locator(".ag-row-btn").first().waitFor();
		await page.open(p);
		await p.waitForTimeout(400);
		const seen = await p.evaluate((want) => {
			const shown = (e) => e.getClientRects().length > 0 && getComputedStyle(e).visibility !== "hidden";
			const meters = [...document.querySelectorAll(".meter")].filter(shown).map((m) => {
				const r = m.getBoundingClientRect();
				const fill = m.querySelector(".meter-fill");
				return { h: r.height, radius: parseFloat(getComputedStyle(m).borderTopLeftRadius), fill: fill ? fill.getBoundingClientRect().width : null };
			});
			const own = [...document.querySelectorAll(".host-gauge-bar, .vt-bar, .use-bar, [class$='-bar'] > i[style*='width']")].filter(shown).length;
			return { meters, wanted: [...document.querySelectorAll(want)].filter(shown).length, own };
		}, page.want);
		check(seen.wanted > 0, `${at}: shows its meters (${seen.wanted})`);
		check(seen.meters.every((m) => Math.round(m.h) === 6), `${at}: every meter is 6px tall (${[...new Set(seen.meters.map((m) => m.h))].join(", ")})`);
		check(seen.meters.every((m) => m.radius >= m.h / 2), `${at}: every meter is fully rounded`);
		check(seen.meters.every((m) => m.fill === null || m.fill >= 6), `${at}: every fill is at least as wide as it is tall`);
		check(seen.own === 0, `${at}: no bar of its own beside the shared meter (${seen.own})`);
		await p.close();
	}
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
