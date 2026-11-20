// An agent copying to the clipboard (OSC 52) on the demo agent terminal
// (?demo=agents). &osc52=1 has the agent copy once its transcript ends, with
// no action from the owner; &osc52=select has it copy when the mouse is
// released over it, as Claude Code does with its own selection.
// Right after the owner's selection the text is copied silently; with no
// recent action a quiet Copy chip sits in the header for a few seconds; the
// Never setting (Settings > Appearance) ignores the agent. No dialog, ever.
// Usage: node clipboard.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { settings } from "./settings-nav.mjs";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
let failed = 0;
const check = (ok, what) => (ok ? console.log(`ok   ${what}`) : (failed++, console.log(`FAIL ${what}`)));

const browser = await chromium.launch(launch);
const SENTINEL = "nothing copied yet";

/** A fresh context with clipboard access, the clipboard holding a known value. */
async function fresh(variant = { viewport: { width: 1280, height: 860 }, scheme: "light" }) {
	const ctx = await browser.newContext({ viewport: variant.viewport, colorScheme: variant.scheme });
	await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: base });
	const page = await ctx.newPage();
	return { ctx, page };
}

const clip = (page) => page.evaluate(() => navigator.clipboard.readText());

/** Opens the demo agent's terminal and waits for its transcript. */
async function openAgent(page, osc52) {
	await page.goto(`${base}/?demo=agents&osc52=${osc52}`);
	await page.locator(".ag-row-btn").first().click();
	await page.waitForFunction(() => document.querySelector(".xterm-rows")?.textContent.includes("Yes, run it on staging"), null, { timeout: 20_000 });
	await page.evaluate((t) => navigator.clipboard.writeText(t), SENTINEL);
}

/** Drags across the terminal, as the owner selecting text in an agent's TUI. */
async function select(page) {
	const r = await page.locator(".xterm-screen").boundingBox();
	await page.mouse.move(r.x + 20, r.y + 20);
	await page.mouse.down();
	await page.mouse.move(r.x + 200, r.y + 40, { steps: 5 });
	await page.mouse.up();
}

const noDialog = (page) => page.evaluate(() => !document.querySelector('[role="dialog"], [role="alertdialog"], .term-ask') && !document.body.textContent.includes("wants to copy"));
const chip = (page) => page.getByRole("button", { name: "Copy what the agent sent" });

// (a) Right after a selection: copied silently, no chip, no dialog.
{
	const { ctx, page } = await fresh();
	await openAgent(page, "select");
	await select(page);
	let got = await clip(page);
	for (let end = Date.now() + 5_000; got !== "selected by the agent" && Date.now() < end; got = await clip(page)) await page.waitForTimeout(100);
	check(got === "selected by the agent", `after a selection, the agent's copy reaches the clipboard (it holds ${JSON.stringify(got)})`);
	check(await noDialog(page), "after a selection, no dialog asks about it");
	check(!(await chip(page).isVisible()), "after a selection, no Copy chip is offered");
	await ctx.close();
}

// (b) No recent action: a quiet chip in the header that vanishes; clicking it copies.
for (const v of [
	{ name: "desktop-light", viewport: { width: 1280, height: 860 }, scheme: "light" },
	{ name: "phone-dark", viewport: { width: 390, height: 844 }, scheme: "dark" },
]) {
	const { ctx, page } = await fresh(v);
	await openAgent(page, "1");
	const shown = await chip(page).waitFor({ timeout: 5_000 }).then(() => true, () => false);
	check(shown, `${v.name}: with no recent action, a Copy chip appears`);
	if (shown) {
		const facts = await chip(page).evaluate((b) => ({ inHeader: !!b.closest(".page-bar, header"), weight: Number(getComputedStyle(b).fontWeight), icon: !!b.querySelector("svg.lucide-clipboard") }));
		check(facts.inHeader, `${v.name}: the chip sits in the page header`);
		check(facts.weight <= 500, `${v.name}: the chip's words are not bold (weight ${facts.weight})`);
		check(facts.icon, `${v.name}: the chip shows the clipboard icon`);
		await page.screenshot({ path: `${out}/clipboard-chip-${v.name}.png` });
	}
	check(await noDialog(page), `${v.name}: with no recent action, no dialog asks about it`);
	check((await clip(page)) === SENTINEL, `${v.name}: with no recent action, the clipboard is untouched`);
	const gone = await chip(page).waitFor({ state: "detached", timeout: 7_000 }).then(() => true, () => false);
	check(gone, `${v.name}: the chip goes away by itself`);
	await ctx.close();
}
{
	const { ctx, page } = await fresh();
	await openAgent(page, "1");
	await chip(page).click();
	check((await clip(page)) === "copied by the agent", "clicking the chip copies what the agent sent");
	check(!(await chip(page).isVisible()), "the chip goes once used");
	await ctx.close();
}

/** Chooses a Clipboard from agents option in Settings > Appearance. */
async function choose(page, label) {
	await page.goto(`${base}/?demo=agents`);
	await page.locator("[data-agent]").first().waitFor();
	await settings(page, "appearance");
	await page.getByRole("radiogroup", { name: "Clipboard from agents" }).getByRole("radio", { name: label }).click();
}

// Always ask: even right after a selection, only the chip.
{
	const { ctx, page } = await fresh();
	await choose(page, "Always ask");
	await openAgent(page, "select");
	await select(page);
	check(await chip(page).waitFor({ timeout: 5_000 }).then(() => true, () => false), "Always ask: after a selection, the chip is offered");
	check((await clip(page)) === SENTINEL, "Always ask: nothing is copied without the click");
	await ctx.close();
}

// (c) Never: nothing at all, with or without a selection.
{
	const { ctx, page } = await fresh();
	await choose(page, "Never");
	await page.screenshot({ path: `${out}/clipboard-appearance-never.png` });
	await openAgent(page, "1");
	await page.waitForTimeout(1_000);
	check(!(await chip(page).isVisible()) && (await noDialog(page)), "Never: no chip and no dialog");
	await openAgent(page, "select");
	await select(page);
	await page.waitForTimeout(1_000);
	check(!(await chip(page).isVisible()) && (await noDialog(page)), "Never: after a selection, no chip and no dialog");
	check((await clip(page)) === SENTINEL, "Never: the clipboard is untouched");
	await ctx.close();
}

await browser.close();
if (failed) {
	console.log(`${failed} failed`);
	process.exit(1);
}
