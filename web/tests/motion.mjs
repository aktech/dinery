// Motion on the demo data (?demo=agents), desktop and phone: each check makes something happen (an agent's state
// changes, an agent starts, a row leaves, a toast goes, a panel or dialog opens and closes) and looks at what moved.
// Motion plays on such events only, never at a first draw.
// Usage: node motion.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

/** Every animation script starts from here on, by the class of what it moves. */
const recordScripted = () => {
	window.__played = [];
	const animate = Element.prototype.animate;
	Element.prototype.animate = function (frames, timing) {
		window.__played.push(String(this.className));
		return animate.call(this, frames, timing);
	};
};
const played = (p) => p.evaluate(() => window.__played.splice(0));

/** Stops the row's agent, or deletes it, with its own buttons (shown on hover): each asks once more. Pressed in
 * the page, so a row under the sticky bar is pressed too. */
async function rowAction(row, which) {
	// Shell, then Stop when it can stop; Delete is always last.
	const b = which === "stop" ? row.locator(".card-act").nth(1) : row.locator(".card-act").last();
	await b.evaluate((e) => e.click());
	await b.evaluate((e) => e.click());
}

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const [w, h] of [
	[1440, 900],
	[390, 844],
]) {
	const at = `${w}px`;
	const p = await browser.newPage({ viewport: { width: w, height: h } });
	await p.addInitScript(() => localStorage.setItem("dine.agents.byRepo", "1"));
	await p.addInitScript(recordScripted);
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".ag-row-btn").first().waitFor();
	await p.waitForTimeout(400);

	// A first draw plays no state change.
	const first = await p.evaluate(() => ({ marks: document.querySelectorAll(".ag-row .glyph.changed").length, words: document.querySelectorAll(".ag-row .m-swap").length }));
	check(first.marks === 0 && first.words === 0, `${at}: the first draw plays no state change (${first.marks} marks, ${first.words} words)`);

	// A state that changes plays once, in its own row only.
	const working = p.locator(".ag-row").filter({ hasText: "Working" }).first();
	const id = await working.locator(".ag-row-btn").getAttribute("data-agent");
	await rowAction(working, "stop");
	const stopped = p.locator(".ag-row").filter({ has: p.locator(`.ag-row-btn[data-agent="${id}"]`) });
	await stopped.locator(".glyph.changed").waitFor({ timeout: 5000 });
	check((await stopped.locator(".m-swap").count()) === 1, `${at}: the stopped agent's state word swaps in`);
	check((await p.locator(".ag-row .glyph.changed").count()) === 1, `${at}: no other row's state mark plays`);
	const loops = await stopped.evaluate((r) => r.querySelector(".glyph.changed").getAnimations().filter((a) => a.effect.getTiming().iterations === Infinity).length);
	check(loops === 0, `${at}: the changed mark plays once, it does not loop`);

	await p.close();
}

// Starting an agent: the setup screen rises in, and each step's words swap in as it begins.
for (const [w, h] of [
	[1440, 900],
	[390, 844],
]) {
	const p = await browser.newPage({ viewport: { width: w, height: h } });
	await p.goto(`${base}/new?demo=agents`);
	await p.locator("textarea").first().fill("Fix the flaky checkout test");
	await p.getByRole("button", { name: /Start agent/ }).click();
	const screen = p.locator(".boot-screen");
	await screen.waitFor();
	check(await screen.evaluate((e) => e.getAnimations().some((a) => a.animationName === "m-rise")), `${w}px: the setup screen rises in`);
	const lines = new Set();
	for (let i = 0; i < 60 && lines.size < 2; i++) {
		const t = await p.evaluate(() => document.querySelector(".boot-detail .m-swap")?.textContent);
		if (t) lines.add(t);
		await p.waitForTimeout(100);
	}
	check(lines.size >= 2, `${w}px: each step's words swap in (${[...lines].join(" / ")})`);
	await p.close();
}

await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
