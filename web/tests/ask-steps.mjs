// The command bar's ask while it works, end to end on the demo data with the
// model stubbed (window.dineProposeStub is its answer, streamed one field at
// a time every window.dineProposeDelay ms): each real step shows and ends,
// the machine's model is named, decided fields appear and one can be picked
// to open the form at it, Esc cancels back to the sentence, a failure says
// why and Try again recovers. At desktop and phone (390px) widths.
// Usage: node ask-steps.mjs <base-url>
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const SENTENCE = "review https://github.com/example-org/widget/pull/12";
const ANSWER = {
	kind: "start_agent",
	name: null,
	prompt: "Review https://github.com/example-org/widget/pull/12",
	repos: ["https://github.com/example-org/widget"],
	agent: "claude",
	model: null,
	credentials: null,
	network: { kind: "unspecified", hosts: [], connector: null },
	machine: null,
	delegate: null,
	browser_profiles: [],
	workflow: null,
	when: null,
	page: null,
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const [w, h] of [
	[1280, 860],
	[390, 844],
]) {
	const at = `${w}px`;
	const ctx = await browser.newContext({ viewport: { width: w, height: h }, hasTouch: w < 500 });
	await ctx.addInitScript((answer) => {
		window.dineProposeStub = answer;
		window.dineProposeDelay = 250;
	}, ANSWER);
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `${at}: page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	const field = p.getByRole("combobox", { name: /^Search/ });
	const open = async () => {
		await p.keyboard.press("Control+k");
		await field.waitFor();
		await field.fill(SENTENCE);
		await field.press("Enter");
	};

	// A long request is all readable: it wraps, starts at the left, and clears the esc chip.
	await p.keyboard.press("Control+k");
	await field.fill(`${SENTENCE} and also check every comment from alice@example.com on the example-org/widget repository before anything else, then summarise`);
	const geo = await p.evaluate(() => {
		const pal = document.querySelector(".palette").getBoundingClientRect();
		const ta = document.querySelector(".pal-input textarea");
		const t = ta.getBoundingClientRect();
		const kbd = document.querySelector(".pal-input .kbd").getBoundingClientRect();
		const label = document.querySelector("#pal-list .pal-main").getBoundingClientRect();
		const r = Math.round;
		return { lines: r(t.height / parseFloat(getComputedStyle(ta).lineHeight)), scrolled: ta.scrollLeft, clear: kbd.width === 0 || r(t.right) <= r(kbd.left), gap: [t.right, kbd.left], text: r(t.left - pal.left), label: r(label.left - pal.left), left: r(pal.left), right: r(innerWidth - pal.right), width: r(pal.width) };
	});
	check(geo.lines >= 2 && geo.scrolled === 0, `${at}: a long request wraps onto ${geo.lines} lines, nothing scrolled off`);
	check(geo.clear, `${at}: the text never runs under the esc chip, where there is one (${geo.gap})`);
	check(geo.text === geo.label, `${at}: the sentence and the results start in one column (${geo.text}px, ${geo.label}px)`);
	check(w < 500 ? geo.left === 16 && geo.right === 16 : geo.width <= 720, `${at}: the bar is ${geo.width}px, ${geo.left}px from the left and ${geo.right}px from the right`);
	await p.keyboard.press("Escape");

	// The steps, as they happen.
	await open();
	const steps = p.locator(".ask-step");
	await p.locator(".ask-step.doing", { hasText: "Asking stub/model on" }).waitFor({ timeout: 5000 }).catch(() => {});
	const labels = await steps.evaluateAll((es) => es.map((e) => `${e.className.replace("ask-step ", "")}: ${e.textContent}`));
	check(labels.some((l) => /^done: Reading your credentials \(\d+\)/.test(l)), `${at}: credentials read, with how many: ${labels.join(" | ")}`);
	check(labels.some((l) => /^done: Looking up repositories \(\d+\)/.test(l)), `${at}: repositories looked up, with how many`);
	check(labels.some((l) => /^done: Sending to /.test(l)), `${at}: sent to the machine`);
	check(labels.some((l) => /^doing: Asking stub\/model on /.test(l)), `${at}: the model and machine are named while it runs`);
	check((await p.locator(".ask-dot").count()) === 1, `${at}: only the running step has the indicator`);
	const cols = await p.evaluate(() => {
		const x = document.querySelector(".palette").getBoundingClientRect().left;
		return [...document.querySelectorAll(".ask-label, .pal-input textarea")].map((e) => Math.round(e.getBoundingClientRect().left - x));
	});
	check(new Set(cols).size === 1, `${at}: the steps start where the sentence does: ${[...new Set(cols)].join(", ")}px`);
	if (process.env.SHOTS) await p.locator(".palette").screenshot({ path: `${process.env.SHOTS}/ask-${w}-steps.png` });

	// Fields as they are decided; pick the task to open the form at it.
	const task = p.locator(".ask-field", { hasText: "Task" });
	await task.waitFor({ timeout: 5000 }).catch(() => {});
	check((await task.count()) === 1, `${at}: the task shows once decided`);
	await task.click().catch(() => {});
	check((await task.getAttribute("aria-pressed").catch(() => null)) === "true", `${at}: the picked field is marked`);
	await p.locator(".ask-field", { hasText: "Repository" }).waitFor({ timeout: 5000 }).catch(() => {});
	const repoLine = (await p.locator(".ask-field", { hasText: "Repository" }).textContent().catch(() => "")) ?? "";
	check(repoLine.includes("example-org/widget"), `${at}: the linked repository is decided: ${repoLine}`);
	if (process.env.SHOTS) await p.locator(".palette").screenshot({ path: `${process.env.SHOTS}/ask-${w}-fields.png` });
	await p.locator(".palette #prompt").waitFor({ timeout: 10000 }).catch(() => {});
	check((await p.locator(".palette #prompt").inputValue().catch(() => "")) === ANSWER.prompt, `${at}: the form opens filled in`);
	const focused = await p.evaluate(() => document.activeElement?.id);
	check(focused === "prompt", `${at}: the form opens at the picked field, focus on ${focused}`);
	const overflow = await p.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
	check(overflow <= 0, `${at}: nothing is wider than the screen (${overflow}px)`);
	if (process.env.SHOTS) await p.locator(".palette").screenshot({ path: `${process.env.SHOTS}/ask-${w}-form.png` });
	await p.keyboard.press("Escape");
	await p.keyboard.press("Escape");

	// Esc while asking cancels, back at the sentence.
	await open();
	await steps.first().waitFor({ timeout: 5000 }).catch(() => {});
	await p.keyboard.press("Escape");
	check((await p.locator(".ask-steps").count()) === 0 && (await field.inputValue()) === SENTENCE, `${at}: Esc cancels and keeps the sentence to edit`);
	check((await p.locator("#pal-list").count()) === 1, `${at}: the results are back`);
	await p.waitForTimeout(2500);
	check((await p.locator(".palette #prompt").count()) === 0, `${at}: a cancelled ask never opens the form`);

	// A failure says why; Try again recovers.
	await p.evaluate(() => {
		window.saved = window.dineProposeStub;
		delete window.dineProposeStub;
	});
	await field.press("Enter");
	const alert = p.locator(".palette [role=alert]");
	await alert.waitFor({ timeout: 5000 }).catch(() => {});
	const why = (await alert.textContent().catch(() => "")) ?? "";
	check(why.includes("the demo has no model to ask"), `${at}: the exact reason is shown: ${why}`);
	check((await p.locator(".ask-step.failed").count()) === 1, `${at}: the step it stopped at is marked`);
	if (process.env.SHOTS) await p.locator(".palette").screenshot({ path: `${process.env.SHOTS}/ask-${w}-error.png` });
	await p.evaluate(() => {
		window.dineProposeStub = window.saved;
	});
	await p.getByRole("button", { name: "Try again" }).click().catch(() => {});
	await p.locator(".palette #prompt").waitFor({ timeout: 10000 }).catch(() => {});
	check((await p.locator(".palette #prompt").count()) === 1, `${at}: Try again asks again and opens the form`);
	await ctx.close();
}
await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
