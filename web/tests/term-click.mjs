// With a mouse, a click on a published document's address in an agent's terminal opens its page in the app, and a click
// with Ctrl or Command held opens it in a new tab and leaves the terminal where it is, as on any link of the app. On the
// demo data (?demo=agents). Touch is term-touch.mjs.
// Usage: node term-click.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const DOC = "/artifacts/0a1b2c3d4e5f6071";

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const key of [null, "Control", "Meta"]) {
	const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
	const p = await ctx.newPage();
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await p.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "agent", machine: "m-workstation", agent: "a1b2c3d4:0" }, replace: false } })));
	await p.locator(".term-host .xterm-rows", { hasText: "No, show me the SQL first" }).waitFor();
	await p.waitForTimeout(300);
	const terminal = p.url();
	// The middle of a character of the address, in page pixels.
	const at = await p
		.locator(".term-host .xterm-rows > div", { hasText: DOC })
		.first()
		.evaluate((row) => {
			const walk = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
			let i = row.textContent.indexOf("/artifacts/") + 3;
			for (let n = walk.nextNode(); n; n = walk.nextNode()) {
				if (i < n.length) {
					const range = document.createRange();
					range.setStart(n, i);
					range.setEnd(n, i + 1);
					const r = range.getBoundingClientRect();
					return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
				}
				i -= n.length;
			}
		});
	if (key) await p.keyboard.down(key);
	// xterm finds the link under the pointer as it moves.
	await p.mouse.move(at.x - 10, at.y);
	await p.mouse.move(at.x, at.y);
	await p.waitForTimeout(200);
	await p.mouse.click(at.x, at.y);
	if (key) await p.keyboard.up(key);
	await p.waitForTimeout(800);
	const tab = ctx.pages()[1];
	if (!key) check(new URL(p.url()).pathname === DOC && !tab, `a click opens the document in the app (${p.url()})`);
	else {
		check(p.url() === terminal, `${key}-click leaves the terminal where it is (${p.url()})`);
		check(!!tab && new URL(tab.url()).pathname === DOC, `and opens the document in a new tab (${tab?.url() ?? "none"})`);
		if (tab) check(await tab.locator(".run-head h1", { hasText: "Billing migration report" }).waitFor({ timeout: 5000 }).then(() => true, () => false), "which shows it");
	}
	await ctx.close();
}

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
