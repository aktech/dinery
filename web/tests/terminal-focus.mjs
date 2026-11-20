// The agent's terminal takes the keyboard by itself, on the demo data
// (?demo=agents), so typing and dictation land in the agent: on opening an
// agent page, on switching to another agent, when the window comes back and
// after a re-attach (the demo re-attaches when the tab turns visible). A field
// the person is in keeps the keyboard. I jumps back into the terminal from
// elsewhere on the page. The demo terminal echoes typed text, so what reaches
// it shows on its screen.
// Usage: node terminal-focus.mjs <base-url> [out-dir]
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base, out] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const agent = (id) => ({ name: "agent", machine: "m-workstation", agent: id });
const inTerminal = (p) => p.evaluate(() => !!document.activeElement?.closest(".term-host"));
const screen = (p) => p.locator(".term-host .xterm-rows").innerText();
/** Waits until the terminal has the keyboard and its transcript has played (the dialog box is its last line). */
const ready = async (p) => {
	await p.waitForFunction(() => !!document.activeElement?.closest(".term-host"), null, { timeout: 5000 }).catch(() => {});
	await p.locator(".term-host .xterm-rows", { hasText: "No, show me the SQL first" }).waitFor({ timeout: 8000 });
};
/** Types a word and says whether the terminal echoed it. */
const typed = async (p, word) => {
	await p.keyboard.type(word);
	return p
		.locator(".term-host .xterm-rows", { hasText: word })
		.waitFor({ timeout: 3000 })
		.then(() => true, () => false);
};

for (const scheme of ["light", "dark"]) {
	const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: scheme });
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `${scheme}: page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();

	// Opening an agent page: no click into the terminal, typing lands there.
	await go(p, agent("a1b2c3d4:0"));
	await ready(p);
	check(await inTerminal(p), `${scheme}: the terminal has the keyboard when the agent page opens`);
	check(await typed(p, "hello"), `${scheme}: text typed without clicking reaches the terminal`);
	// The focus state: corner brackets over the terminal, gone without the keyboard, the terminal's size unchanged.
	const brackets = () => p.locator(".term-stage").evaluate((el) => getComputedStyle(el, "::after").content);
	const focusedBox = await p.locator(".term-host").boundingBox();
	check((await brackets()) !== "none", `${scheme}: the focused terminal draws its focus brackets`);
	check(!(await p.locator(".foot-jump").isVisible()), `${scheme}: the footer hint stays hidden while the terminal has the keyboard`);
	if (out) await p.screenshot({ path: `${out}/terminal-focus-${scheme}.png` });
	await p.evaluate(() => document.activeElement?.blur());
	check((await brackets()) === "none", `${scheme}: no focus brackets while the terminal does not have the keyboard`);
	check(await p.locator(".foot-jump").isVisible(), `${scheme}: the footer says I goes back to the terminal while it does not have the keyboard`);
	const blurredBox = await p.locator(".term-host").boundingBox();
	check(JSON.stringify(focusedBox) === JSON.stringify(blurredBox), `${scheme}: the focus state does not change the terminal's size`);
	if (out) await p.screenshot({ path: `${out}/terminal-blurred-${scheme}.png` });

	// Switching to another agent: the new terminal takes the keyboard.
	await go(p, agent("e5f6a7b8:0"));
	await p.locator(".term-host .xterm-rows", { hasText: "hello" }).waitFor({ state: "detached", timeout: 5000 }).catch(() => {});
	await ready(p);
	check(await inTerminal(p), `${scheme}: the terminal has the keyboard after switching agents`);
	check(await typed(p, "second"), `${scheme}: typing after the switch lands in the new agent's terminal`);

	await p.evaluate(() => document.activeElement?.blur());
	// The window coming back gives the terminal the keyboard.
	await p.evaluate(() => dispatchEvent(new Event("focus")));
	check(await inTerminal(p), `${scheme}: the terminal takes the keyboard when the window regains focus`);

	// An open dialog keeps the keyboard when the window comes back: Select text.
	await p.getByRole("button", { name: "Select and copy text" }).click();
	const pick = p.getByRole("dialog", { name: "Select text" });
	await pick.locator("pre").focus();
	await p.evaluate(() => dispatchEvent(new Event("focus")));
	check(await pick.evaluate((el) => el.contains(document.activeElement)), `${scheme}: the Select text dialog keeps the keyboard when the window regains focus`);
	await pick.getByRole("button", { name: "Done" }).click();
	await pick.waitFor({ state: "detached" });

	// A field the person is in keeps the keyboard, also after a re-attach: the command bar's.
	await p.getByRole("button", { name: "Search", exact: true }).click();
	const search = p.getByRole("combobox", { name: /^Search/ });
	await search.waitFor();
	await p.evaluate(() => {
		dispatchEvent(new Event("focus"));
		document.dispatchEvent(new Event("visibilitychange"));
	});
	await p.waitForTimeout(1500);
	check(await search.evaluate((el) => el === document.activeElement), `${scheme}: the command bar's field keeps the keyboard through window focus and a re-attach`);
	await p.keyboard.press("Escape");
	await search.waitFor({ state: "detached" });

	// I jumps back into the terminal from elsewhere on the page.
	await p.getByRole("button", { name: "More", exact: true }).focus();
	check(!(await inTerminal(p)), `${scheme}: a button in the agent bar has the keyboard`);
	const shown = await screen(p);
	await p.keyboard.press("i");
	check(await inTerminal(p), `${scheme}: I moves the keyboard back into the terminal`);
	await p.waitForTimeout(300);
	check((await screen(p)) === shown, `${scheme}: the I that jumped is not typed into the terminal`);

	// I typed in a field is a letter, not a jump.
	await p.getByRole("button", { name: "Search", exact: true }).click();
	await search.waitFor();
	await p.keyboard.press("i");
	check(await search.evaluate((el) => el === document.activeElement && el.value === "i"), `${scheme}: I typed in the command bar stays in its field`);
	await p.keyboard.press("Escape");
	await search.waitFor({ state: "detached" });

	// After a re-attach (the tab turning visible re-attaches in the demo) the terminal has the keyboard again.
	// Blurred straight after the event, so only the re-attach itself can give the keyboard back.
	await p.evaluate(() => {
		document.dispatchEvent(new Event("visibilitychange"));
		document.activeElement?.blur();
	});
	await p.waitForTimeout(300);
	await ready(p);
	check(await inTerminal(p), `${scheme}: the terminal takes the keyboard after it re-attaches`);
	check(await typed(p, "again"), `${scheme}: typing after the re-attach reaches the terminal`);
	await ctx.close();
}

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
