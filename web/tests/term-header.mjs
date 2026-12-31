// A terminal page's header (the Browser page and an agent's page) sits on the same paper as every other page's
// header, so its words take the page's ink, not the terminal's: the current page's title (.crumb.current) and the
// agent's title match All agents' title colour and read at 4.5:1 or more on the bar. Light and dark, demo data.
// Usage: node term-header.mjs <base-url>
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const where = { machine: "m-workstation", agent: "a1b2c3d4:0" };
// The colour of the first visible element, and the bar it sits on.
const look = (p, sel) =>
	p.evaluate((sel) => {
		const el = [...document.querySelectorAll(sel)].find((e) => e.getClientRects().length);
		if (!el) return null;
		return { color: getComputedStyle(el).color, bar: getComputedStyle(el.closest(".page-bar")).backgroundColor };
	}, sel);
const lum = (c) => {
	const [r, g, b] = c.match(/[\d.]+/g).slice(0, 3).map((v) => {
		const s = v / 255;
		return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	});
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a, b) => {
	const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
	return (x + 0.05) / (y + 0.05);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const theme of ["light", "dark"]) {
	const p = await browser.newPage({ viewport: { width: 1440, height: 900 } });
	await p.addInitScript((t) => localStorage.setItem("dine.theme", t), theme);
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await p.waitForTimeout(800);
	const page = await look(p, ".crumb.current");
	check(!!page, `${theme}: All agents shows its title in the header`);
	if (!page) continue;

	await go(p, { name: "browser", ...where, url: "http://localhost:3000" });
	await p.locator(".page-frame.term .crumb.current").waitFor();
	const crumb = await look(p, ".page-frame.term .crumb.current");
	check(crumb.color === page.color, `${theme}: the Browser page's title has the page's ink, ${page.color} (${crumb.color})`);
	const c1 = contrast(crumb.color, crumb.bar);
	check(c1 >= 4.5, `${theme}: the Browser page's title reads at 4.5:1 or more on its bar (${c1.toFixed(2)})`);

	await go(p, { name: "agent", ...where });
	await p.locator(".page-frame.term .term-title").first().waitFor();
	const title = await look(p, ".page-frame.term .term-title");
	check(title.color === page.color, `${theme}: the agent page's title has the page's ink, ${page.color} (${title.color})`);
	const c2 = contrast(title.color, title.bar);
	check(c2 >= 4.5, `${theme}: the agent page's title reads at 4.5:1 or more on its bar (${c2.toFixed(2)})`);
	await p.close();
}
await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
