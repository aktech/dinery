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

	// A first draw plays no state change and moves no row.
	const first = await p.evaluate(() => ({ marks: document.querySelectorAll(".ag-row .glyph.changed").length, words: document.querySelectorAll(".ag-row .m-swap").length }));
	check(first.marks === 0 && first.words === 0, `${at}: the first draw plays no state change (${first.marks} marks, ${first.words} words)`);
	check((await played(p)).length === 0, `${at}: the first draw moves no row`);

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

	// A deleted row fades where it was and the rows below glide up; nothing is left over.
	await played(p);
	const rows = await p.locator(".ag-row[data-motion-key]").count();
	await rowAction(p.locator(".ag-row").filter({ hasText: "Idle" }).first(), "delete");
	await p.waitForFunction((n) => document.querySelectorAll(".ag-row[data-motion-key]").length === n - 1, rows, { timeout: 5000 });
	check((await p.locator(".ag-table > .ag-row").count()) === 1, `${at}: the deleted row stays a moment, laid over the list`);
	const moves = await played(p);
	check(moves.filter((c) => /ag-row|repo-title/.test(c)).length > 1, `${at}: the rows below glide up (${moves.length} moved)`);
	await p.waitForTimeout(400);
	check((await p.locator(".ag-table > .ag-row").count()) === 0, `${at}: the deleted row is gone once it faded`);

	// Choosing another tab redraws the list still.
	await p.locator(".segmented.pills button").filter({ hasText: /^Idle/ }).click();
	await p.waitForTimeout(100);
	await p.locator(".segmented.pills button").filter({ hasText: /^All/ }).click();
	await p.waitForTimeout(100);
	check((await played(p)).length === 0, `${at}: a tab change moves no row`);

	// Two toasts: when the first goes, the next glides to its place.
	await rowAction(p.locator(".ag-row").filter({ hasText: "Idle" }).first(), "delete");
	await p.waitForTimeout(600);
	await rowAction(p.locator(".ag-row").filter({ hasText: "Idle" }).first(), "delete");
	await p.locator(".toast").nth(1).waitFor();
	await played(p);
	await p.waitForFunction(() => document.querySelectorAll(".toast").length === 1, null, { timeout: 8000 });
	check((await played(p)).some((c) => /\btoast\b/.test(c)), `${at}: when a toast goes, the next one glides to its place`);

	// The bell's panel grows in and shrinks away.
	await p.locator(".bell-btn:visible").first().click();
	const panel = p.locator(".bell-panel");
	await panel.waitFor();
	check((await panel.evaluate((e) => e.getAnimations().length)) > 0, `${at}: the notifications panel opens with motion`);
	await p.keyboard.press("Escape");
	check((await p.locator(".bell-panel.closing").count()) === 1, `${at}: closed, the panel shrinks away before it goes`);
	await p.waitForTimeout(400);
	check((await panel.count()) === 0, `${at}: then it is gone`);

	// A dialog closed leaves a copy that shrinks away, then nothing.
	if (w > 760) await p.getByText("Select all").click();
	// A phone has no Select all; a row is picked with Ctrl as with a long press.
	else await p.locator(".ag-row-btn").first().click({ modifiers: ["Control"] });
	await p.locator(".bulk-bar button, .bulk-top button").filter({ hasText: /Delete/ }).first().click();
	await p.getByRole("alertdialog").waitFor();
	await p.keyboard.press("Escape");
	check((await p.locator(".bulk-dialog-wrap.leaving").count()) === 1, `${at}: a closed dialog shrinks away`);
	check((await p.getByRole("alertdialog").count()) === 0, `${at}: the closing copy is not a dialog any more`);
	await p.waitForTimeout(400);
	check((await p.locator(".bulk-dialog-wrap").count()) === 0, `${at}: then it is gone`);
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

// Reduced motion: a delete leaves nothing to fade and moves no row.
const p = await browser.newPage({ viewport: { width: 1440, height: 900 }, reducedMotion: "reduce" });
await p.addInitScript(recordScripted);
await p.goto(`${base}/?demo=agents`);
await p.locator(".ag-row-btn").first().waitFor();
const rows = await p.locator(".ag-row[data-motion-key]").count();
await rowAction(p.locator(".ag-row").filter({ hasText: "Idle" }).first(), "delete");
await p.waitForFunction((n) => document.querySelectorAll(".ag-row[data-motion-key]").length === n - 1, rows, { timeout: 5000 });
check((await p.locator(".ag-table > .ag-row").count()) === 0, "reduced motion: a deleted row is simply gone");
check((await played(p)).length === 0, "reduced motion: no row moves");

await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
