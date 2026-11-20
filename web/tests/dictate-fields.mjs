// The mic inside every plain-language text field (dictate-field.tsx), on the demo (?demo=agents&speech=server, whose
// speech server hears Chromium's fake microphone): New agent's prompt, New schedule's prompt, New workflow's
// instructions and default prompt, and the command bar's sentence. Each field has the mic inside it at its right edge,
// reachable from the keyboard; recording turns it into Cancel, the waves, Stop and Send inside the field; Stop puts
// what was said in at the cursor and keeps what was typed; Escape cancels; and a mic that cannot start says why in one
// toast, however often it is pressed.
// The box grows with its text, with no resize grip.
// Usage: node dictate-fields.mjs <base-url> [shots-dir]
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base, shots] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const forms = [
	{ name: "new-agent", open: (p) => go(p, { name: "new" }), fields: ["#prompt"], box: ".na-compose" },
	{ name: "new-schedule", open: (p) => go(p, { name: "schedule-new" }), fields: ["#sch-prompt"] },
	{ name: "new-workflow", open: (p) => go(p, { name: "workflow-new" }), fields: ["#def-instructions", "#def-prompt"] },
	{ name: "command-bar", open: (p) => p.keyboard.press("Control+k"), fields: [".pal-input textarea"], box: ".pal-input" },
];
const labels = (p, field) => p.locator(field).locator("xpath=..").locator(".dictate-mic button").evaluateAll((bs) => bs.map((b) => b.getAttribute("aria-label")));

const browser = await chromium.launch({ ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}), args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"] });
for (const [w, h, extra] of [
	[1440, 900, {}],
	[390, 844, { isMobile: true, hasTouch: true }],
]) {
	for (const f of forms) {
		for (const scheme of ["light", "dark"]) {
			const at = `${f.name} at ${w}px, ${scheme}`;
			const ctx = await browser.newContext({ viewport: { width: w, height: h }, colorScheme: scheme, permissions: ["microphone"], ...extra });
			const p = await ctx.newPage();
			p.on("pageerror", (e) => check(false, `${at}: page error: ${e.message}`));
			await p.addInitScript((t) => localStorage.setItem("dine.theme", t), scheme);
			await p.goto(`${base}/?demo=agents&speech=server`);
			await p.locator(".app").waitFor();
			await f.open(p);
			await p.locator(f.fields[0]).waitFor();
			for (const sel of f.fields) {
				// The box is the field's own (.dictate), New agent's prompt card, or the command bar's line.
				const field = p.locator(sel);
				await field.scrollIntoViewIfNeeded();
				const box = await (f.box ? p.locator(f.box) : field.locator("xpath=..")).boundingBox();
				const own = await field.boundingBox();
				const holder = field.locator("xpath=..");
				const mic = await holder.locator('[aria-label="Dictate"]').boundingBox();
				check(!!mic && mic.x >= box.x && mic.x + mic.width <= box.x + box.width + 1 && mic.y >= box.y && mic.y + mic.height <= box.y + box.height + 1, `${at}, ${sel}: the mic is inside the box`);
				// The command bar's esc chip stays at the bar's far right, after the sentence and its mic.
				const edge = f.box === ".pal-input" ? await holder.boundingBox() : box;
				check(!!mic && edge.x + edge.width - (mic.x + mic.width) <= 16, `${at}, ${sel}: at its right edge`);
				// Never over the text: in the footer row under it, or (the command bar's one line) after it.
				const clear = f.box === ".pal-input" ? mic.x >= own.x + own.width - 1 : mic.y >= own.y + own.height - 1;
				check(!!mic && clear, `${at}, ${sel}: the mic is ${f.box === ".pal-input" ? "after" : "under"} the text, never over it`);
				const tool = await holder.locator(".dictate-tools .btn").first().boundingBox().catch(() => null);
				if (tool) check(Math.abs(tool.y + tool.height / 2 - (mic.y + mic.height / 2)) <= 1, `${at}, ${sel}: the mic is level with the footer's buttons (${Math.round(tool.y + tool.height / 2)} vs ${Math.round(mic.y + mic.height / 2)})`);
				check((await field.evaluate((el) => getComputedStyle(el).resize)) === "none", `${at}, ${sel}: no resize grip`);
			}
			if (scheme === "light" || shots) {
				// Keyboard: the mic is next after the field; Enter on it records, and the keyboard goes to Stop.
				const sel = f.fields[0];
				await p.locator(sel).focus();
				// Left to right: the footer's own buttons first, then the mic, all before leaving the box.
				let tabs = 0;
				while (tabs < 4 && !(await p.evaluate(() => document.activeElement?.getAttribute("aria-label") === "Dictate" || !document.activeElement?.closest(".dictate")))) {
					await p.keyboard.press("Tab");
					tabs++;
				}
				check(await p.evaluate(() => document.activeElement?.getAttribute("aria-label") === "Dictate"), `${at}: Tab from the field reaches the mic, inside the box (${tabs} presses)`);
				await p.locator(sel).fill("Fix the bug");
				await p.locator(sel).evaluate((el) => el.setSelectionRange(3, 3));
				await p.locator(sel).locator("xpath=..").locator('[aria-label="Dictate"]').focus();
				await p.keyboard.press("Enter");
				await p.waitForTimeout(400);
				const rec = await labels(p, sel);
				check(JSON.stringify(rec) === JSON.stringify(["Cancel recording", "Stop recording", "Send"]), `${at}: recording shows Cancel, Stop and Send in the field (${rec.join(", ")})`);
				check(await p.evaluate(() => document.activeElement?.getAttribute("aria-label") === "Stop recording"), `${at}: the keyboard moves to Stop`);
				const strip = await p.locator(sel).locator("xpath=..").locator(".dictate-mic").boundingBox();
				const box = await (f.box ? p.locator(f.box) : p.locator(sel).locator("xpath=..")).boundingBox();
				check(strip.x >= box.x && strip.x + strip.width <= box.x + box.width + 1 && strip.y + strip.height <= box.y + box.height + 1, `${at}: the recording strip stays inside the field`);
				if (shots) await p.screenshot({ path: `${shots}/dictate-${f.name}-${w}-${scheme}-recording.png` });
				// Escape throws the recording away; the form (or the command bar) stays.
				await p.keyboard.press("Escape");
				await p.waitForTimeout(200);
				check(JSON.stringify(await labels(p, sel)) === JSON.stringify(["Dictate"]), `${at}: Escape cancels the recording`);
				check((await p.locator(sel).count()) === 1 && (await p.locator(sel).inputValue()) === "Fix the bug", `${at}: Escape keeps the field and what was typed`);
				// Stop: what was said goes in at the cursor, nothing typed is replaced, the cursor ends after it.
				await p.locator(sel).evaluate((el) => (el.focus(), el.setSelectionRange(3, 3)));
				await p.locator(sel).locator("xpath=..").locator('[aria-label="Dictate"]').click();
				await p.waitForTimeout(3500);
				await p.locator(sel).locator("xpath=..").locator('[aria-label="Stop recording"]').click();
				await p.waitForFunction((s) => document.querySelector(s)?.value !== "Fix the bug", sel, { timeout: 3000 }).catch(() => {});
				const v = await p.locator(sel).inputValue();
				check(/^Fix run the tests\b.* the bug$/.test(v), `${at}: Stop puts the words in at the cursor and keeps the typed text ("${v}")`);
				// The box grows with the text: long text never scrolls inside a short box.
				await p.locator(sel).fill(Array(12).fill("Then run the tests again.").join("\n"));
				const fit = await p.locator(sel).evaluate((el) => [el.scrollHeight, el.clientHeight]);
				check(f.box === ".pal-input" || fit[0] <= fit[1] + 1, `${at}: the box grows with its text (${fit[0]} in ${fit[1]})`);
				await p.locator(sel).fill(v);
				await p.locator(sel).evaluate((el) => (el.focus(), el.setSelectionRange(el.value.length - " the bug".length, el.value.length - " the bug".length)));
				const cur = await p.locator(sel).evaluate((el) => [el.selectionStart, el.value.length - " the bug".length, document.activeElement === el]);
				check(cur[0] === cur[1] && cur[2], `${at}: the field has the keyboard, the cursor after the words (${cur[0]} of ${cur[1]})`);
			}
			if (shots) await p.screenshot({ path: `${shots}/dictate-${f.name}-${w}-${scheme}.png` });
			await ctx.close();
		}
	}
}

// Without a speech server or the browser's own recognition the mic cannot start: it says why, once.
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, permissions: ["microphone"] });
const p = await ctx.newPage();
await p.goto(`${base}/?demo=agents`);
await p.locator(".app").waitFor();
await go(p, { name: "new" });
await p.locator("#prompt").waitFor();
for (let i = 0; i < 3; i++) {
	await p.locator('.dictate [aria-label="Dictate"]').first().click();
	await p.waitForTimeout(300);
}
const said = await p.locator(".toast", { hasText: "Could not dictate" }).allInnerTexts();
check(said.length === 1, `a mic that cannot start says why in one toast, pressed three times (${said.length}: ${said[0] ?? ""})`);
await ctx.close();

await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
