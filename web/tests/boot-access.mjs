// The credentials an agent starts with, on its boot screen, from the demo data
// (?demo=agents): one row per credential under its provider's label, every
// row's logo and name on one left edge, and nothing wider than the screen.
// Usage: node boot-access.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const variants = [
	{ name: "phone-light", viewport: { width: 390, height: 844 }, scheme: "light" },
	{ name: "phone-dark", viewport: { width: 390, height: 844 }, scheme: "dark" },
	{ name: "desktop-light", viewport: { width: 1280, height: 860 }, scheme: "light" },
	{ name: "desktop-dark", viewport: { width: 1280, height: 860 }, scheme: "dark" },
];
let failed = 0;
const check = (ok, what) => (ok ? console.log(`ok   ${what}`) : (failed++, console.log(`FAIL ${what}`)));

const browser = await chromium.launch(launch);
for (const v of variants) {
	const page = await browser.newPage({ viewport: v.viewport, colorScheme: v.scheme });
	await page.goto(`${base}/?demo=agents`);
	await page.locator("[data-agent]").first().waitFor();
	await page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "new" }, replace: false } })));
	await page.locator("#new-agent").waitFor();
	await page.getByRole("button", { name: "Start agent", exact: true }).click();
	await page.locator(".boot-access").waitFor();
	const facts = await page.evaluate(() => {
		const list = document.querySelector(".boot-access");
		const rows = [...list.querySelectorAll(".boot-cred")];
		const left = (sel) => rows.map((r) => Math.round(r.querySelector(sel).getBoundingClientRect().left));
		const wide = [...list.querySelectorAll("*")].filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5).map((e) => e.className || e.tagName);
		return {
			heads: [...list.querySelectorAll(".boot-cred-group")].map((e) => e.textContent.trim()),
			rows: rows.map((r) => r.querySelector(".boot-cred-name").textContent.trim()),
			logos: left(".cred-icon"),
			names: left(".boot-cred-name"),
			weights: [...list.querySelectorAll("*")].map((e) => Number(getComputedStyle(e).fontWeight)),
			scroll: document.documentElement.scrollWidth - innerWidth,
			wide,
			text: list.textContent,
		};
	});
	check(facts.rows.length >= 2, `${v.name}: one row per credential: ${facts.rows.join(" | ")}`);
	check(facts.heads.length >= 1, `${v.name}: grouped under provider labels: ${facts.heads.join(" | ")}`);
	check(new Set(facts.logos).size === 1, `${v.name}: logos share one left edge: ${facts.logos}`);
	check(new Set(facts.names).size === 1, `${v.name}: names share one left edge: ${facts.names}`);
	check(!facts.text.includes("ending …"), `${v.name}: no credential is named by its key ending`);
	check(Math.max(...facts.weights) <= 500, `${v.name}: nothing is bold: max weight ${Math.max(...facts.weights)}`);
	check(facts.scroll <= 1 && facts.wide.length === 0, `${v.name}: nothing overflows sideways: page ${facts.scroll}px, ${facts.wide.join(", ")}`);
	await page.locator(".boot-screen").screenshot({ path: `${out}/boot-access-${v.name}.png` });
	await page.close();
}
await browser.close();
process.exit(failed ? 1 : 0);
