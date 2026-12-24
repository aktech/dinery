// The Network screens' layout check, run in CI: the demo (?demo=agents) on a desktop (1440 and 1100 wide) and a phone
// (390 wide), light and dark. It fails when:
// - on the fleet Network page (1440 and 390 wide), by sandbox and host or Blocked only, a row's host or reason (or any
//   other cell) is cut off by the table's box: on a phone each row stacks its cells instead of hiding columns off to the side;
// - in an agent's side panel, Network tab, a row's detail line leaves the panel (it once took the Network page's
//   drawer style: fixed, 520px wide, over the page);
// - in an agent's footer, the pull request's number is cut short (it once read "#8" for #88 at 1100 wide).
// Usage: node network-layout.mjs <base-url> [out-dir]
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const variants = [
	{ name: "desktop-light", viewport: { width: 1440, height: 900 }, scheme: "light" },
	{ name: "desktop-dark", viewport: { width: 1440, height: 900 }, scheme: "dark" },
	// 1100 wide: the footer only. The Network table there scrolls sideways in its own box, as it is built to.
	{ name: "narrow-dark", viewport: { width: 1100, height: 800 }, scheme: "dark", noTable: true },
	{ name: "phone-light", viewport: { width: 390, height: 844 }, scheme: "light", touch: true },
	{ name: "phone-dark", viewport: { width: 390, height: 844 }, scheme: "dark", touch: true },
];
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);

const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const shot = async (p, v, what) => out && (await p.screenshot({ path: `${out}/network-${v.name}-${what}.png` }));

/** The table's cells that its own box cuts off (it scrolls sideways), in its first rows, as "column: text". */
const cutCells = (p) =>
	p.evaluate(() => {
		const box = document.querySelector(".net-page .net-table");
		if (!box) return ["no table"];
		const b = box.getBoundingClientRect();
		const heads = [...box.querySelectorAll("thead th")].map((th) => th.textContent.trim());
		return [...box.querySelectorAll("tbody tr")].slice(0, 6).flatMap((tr) =>
			[...tr.children].flatMap((td, i) => {
				const r = td.getBoundingClientRect();
				if (r.width === 0 && !td.textContent.trim()) return [];
				return r.left < b.left - 1 || r.right > b.right + 1 || r.right > innerWidth ? [`${heads[i] ?? i}: ${td.textContent.trim().slice(0, 30)}`] : [];
			}),
		);
	});

const browser = await chromium.launch(launch);
for (const v of variants) {
	const ctx = await browser.newContext({ viewport: v.viewport, colorScheme: v.scheme, isMobile: !!v.touch, hasTouch: !!v.touch, serviceWorkers: "block" });
	await ctx.addInitScript((t) => localStorage.setItem("dine.theme", t), v.scheme);
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `${v.name}: page error ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator("[data-agent]").first().waitFor({ timeout: 30_000 });

	// The fleet Network page: every cell of a row on screen, in both views.
	if (!v.noTable) {
		await go(p, { name: "network" });
		await p.locator(".net-page .net-table tbody tr").first().waitFor();
		let cut = await cutCells(p);
		check(cut.length === 0, `${v.name}: Network page, every cell on screen${cut.length ? `; cut off: ${cut.join(", ")}` : ""}`);
		await shot(p, v, "page");
		await p.getByRole("button", { name: "Blocked only" }).click();
		await p.getByRole("region", { name: "Blocked calls" }).waitFor();
		cut = await cutCells(p);
		check(cut.length === 0, `${v.name}: Network page, Blocked only, every cell on screen${cut.length ? `; cut off: ${cut.join(", ")}` : ""}`);
		await p.getByRole("region", { name: "Blocked calls" }).scrollIntoViewIfNeeded();
		await shot(p, v, "blocked");
	}

	if (v.touch) {
		await ctx.close();
		continue;
	}
	// An agent with a pull request (the demo's fix/flaky-checkout), its side panel on Network.
	await p.goto(`${base}/?demo=agents`);
	await p.locator("[data-agent]").first().waitFor({ timeout: 30_000 });
	await p.locator(".ag-row-btn", { hasText: "Fix the flaky checkout test" }).first().click();
	const pull = p.locator(".term-foot .gh-foot");
	await pull.waitFor();
	const foot = await pull.evaluate((a) => {
		const item = a.closest(".foot-item");
		return { text: a.textContent.trim(), cut: item.scrollWidth > item.clientWidth + 1 };
	});
	check(!foot.cut, `${v.name}: footer shows pull request ${foot.text} in full`);
	await p.getByRole("tab", { name: "Network" }).click();
	await p.locator(".net-pane .net-list li").first().waitFor();
	const spill = await p.evaluate(() => {
		const pane = document.querySelector(".net-pane").getBoundingClientRect();
		return [...document.querySelectorAll(".net-pane .net-list li > *")]
			.filter((e) => {
				const r = e.getBoundingClientRect();
				return getComputedStyle(e).position === "fixed" || r.left < pane.left - 1 || r.right > pane.right + 1;
			})
			.map((e) => `${e.className}: ${e.textContent.trim().slice(0, 30)}`);
	});
	check(spill.length === 0, `${v.name}: side panel Network rows stay in the panel${spill.length ? `; outside: ${spill.slice(0, 4).join(", ")}` : ""}`);
	await shot(p, v, "agent");
	await ctx.close();
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
