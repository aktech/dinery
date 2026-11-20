// Flows the other browser tests do not drive, against a real dined:
// starting an agent from the app and following its boot, the terminal's
// keys, ports and menu, Changes and a diff on a repository with real
// changes, a sandbox change that restarts it, profile edits, the sandbox's
// browser, the notifications prompt, a machine going offline, and a reload
// on every screen. iPhone WebKit starts the agent; desktop Chromium reuses it.
// Runs inside a sandbox (scripts/e2e-flows.sh) with the app served on :8080.
// Usage: node flows.mjs <sign-in-dir> <screenshot-dir> <offline-flag-file>
// <sign-in-dir> holds config-a.json from `dine web-config` and receives the
// devices to add (see signin.mjs).
import { chromium, webkit, devices } from "playwright";
import { writeFileSync } from "node:fs";
import { addDevice, useMachineConfig } from "./signin.mjs";
import { settings } from "./settings-nav.mjs";

const [signin, shots, offlineFlag] = process.argv.slice(2);
const APP = "http://localhost:8080/";
// A fresh history entry each time: the app keeps its screen in the entry,
// and going to the same address again comes back to that screen.
let visits = 0;
const home = () => `${APP}?visit=${++visits}`;

const PROMPT = "Tidy the greeting and serve three ports";
// Changes Hello-World (one commit not pushed, one file still modified, one
// new file), serves three ports, then prints every key it receives in hex.
const COMMAND = `sh -c 'printf "Hello from flows\\n" >> README && git commit -qam "Say hello from flows" && printf "more\\n" >> README && printf "print(1)\\n" > app.py; for p in 8000 3000 5173; do (python3 -m http.server $p >/dev/null 2>&1 &); done; echo flows-ready; exec node -e "process.stdin.setRawMode(true); process.stdin.on(\\"data\\", (d) => console.log(\\"key=\\" + d.toString(\\"hex\\")))"'`;

const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const note = (msg) => console.log(`note ${msg}`);

/** Text that spills out of its box, and horizontal page overflow (as in app.mjs). */
async function layoutProblems(page) {
	await page.evaluate(() =>
		Promise.all(
			document
				.getAnimations()
				.filter((a) => a.effect?.getComputedTiming().iterations !== Infinity)
				.map((a) => a.finished.catch(() => {})),
		),
	);
	return page.evaluate(() => {
		const out = [];
		if (document.documentElement.scrollWidth > window.innerWidth + 1) out.push(`page scrolls sideways: ${document.documentElement.scrollWidth} > ${window.innerWidth}`);
		for (const el of document.querySelectorAll("h1,h2,button,label,p,li,span,code,strong,.pill,.machine,nav,header")) {
			if (el.closest(".xterm") || !el.textContent.trim()) continue;
			const cs = getComputedStyle(el);
			if (cs.textOverflow === "ellipsis" || cs.webkitLineClamp !== "none" || cs.overflowX === "auto" || cs.overflowX === "scroll") continue;
			// Screen-reader-only text is 1 px wide on purpose.
			if (el.clientWidth > 1 && el.scrollWidth > el.clientWidth + 1) out.push(`overflows <${el.tagName.toLowerCase()} class="${el.className}"> (${el.scrollWidth} > ${el.clientWidth}): ${el.textContent.trim().slice(0, 40)}`);
			const r = el.getBoundingClientRect();
			// Inside a box that scrolls or clips, the box is what is checked.
			let inScroller = false;
			for (let p = el.parentElement; p && !inScroller; p = p.parentElement) inScroller = getComputedStyle(p).overflowX !== "visible";
			if (!inScroller && r.width > 0 && (r.right > window.innerWidth + 1 || r.left < -1) && !el.closest(".menu-wrap,.palette-wrap,.toasts")) out.push(`off screen <${el.tagName.toLowerCase()} class="${el.className}"> (${Math.round(r.left)}..${Math.round(r.right)} of ${window.innerWidth}): ${el.textContent.trim().slice(0, 40)}`);
		}
		return [...new Set(out)];
	});
}

async function layout(page, name, screen) {
	const p = await layoutProblems(page);
	check(p.length === 0, `${name}: ${screen} layout ${p.length ? JSON.stringify(p) : "clean"}`);
}

const termText = (page) => page.evaluate(() => document.querySelector(".xterm-rows")?.textContent ?? "");
const waitTerm = (page, text, timeout = 30_000) => page.waitForFunction((t) => document.querySelector(".xterm-rows")?.textContent.includes(t), text, { timeout });

/** Which screen is showing, from its own landmarks. */
const screenName = (page) =>
	page.evaluate(() => {
		if (document.querySelector(".signin-screen")) return "sign-in";
		if (document.querySelector(".list-screen")) return "list";
		if (document.querySelector(".ch-screen")) return "changes";
		if (document.querySelector(".ch-code, .ch-diff")) return "diff";
		if (document.querySelector('[data-testid="terminal"]')) return "terminal";
		const section = document.querySelector(".set-section h1")?.textContent;
		if (section) return section;
		if (document.querySelector(".urlbar, .browser-off")) return "browser";
		const t = document.querySelector(".page-crumbs .crumb.current")?.textContent ?? "";
		return t || "unknown";
	}).catch(() => "loading");

/** Reloads and reports where the app lands. */
async function reloadOn(page, name, screen) {
	await page.reload();
	// The machines answer a moment after the page loads; give the screen that long.
	const deadline = Date.now() + 20_000;
	let at = await screenName(page);
	while (at !== screen && Date.now() < deadline) {
		await page.waitForTimeout(250);
		at = await screenName(page);
	}
	check(at === screen, `${name}: reload on ${screen} stays on ${screen} (landed on ${at})`);
	return at;
}

async function step(name, what, f) {
	try {
		await f();
	} catch (e) {
		check(false, `${name}: ${what}: ${String(e.message ?? e).split("\n")[0]}`);
		if (current) await current.screenshot({ path: `${shots}/flows-${name}-failure-${what.replace(/\W+/g, "-")}.png` }).catch(() => {});
	}
}

async function openAgent(page) {
	await page.goto(home());
	const card = page.locator("[data-agent]", { hasText: PROMPT }).first();
	await card.waitFor({ timeout: 60_000 });
	await card.click();
	await page.getByTestId("terminal").waitFor();
	await waitTerm(page, "flows-ready", 60_000);
}

async function openMenuItem(page, label) {
	await page.getByRole("button", { name: "More", exact: true }).click();
	await page.getByRole("menuitem", { name: label }).click();
}

async function run(browserType, device, name, startsAgent) {
	const browser = await browserType.launch();
	const ctx = await browser.newContext({ ...device });
	await useMachineConfig(ctx, `${signin}/config-a.json`);
	const page = await ctx.newPage();
	current = page;
	page.on("pageerror", (e) => console.log(`[${name}] page error: ${e.message}`));
	page.on("console", (m) => m.type() === "error" && console.log(`[${name}] console.error: ${m.text().slice(0, 300)}`));

	await page.goto(APP);
	await page.locator("[data-device-key]").waitFor();
	await addDevice(page, signin, "a", name);
	await page.locator(".list-screen").waitFor({ timeout: 60_000 });
	if (startsAgent) {
		await page.getByText("No agents on your machines yet").waitFor({ timeout: 60_000 });
		await layout(page, name, "empty list");
		note(`${name}: with no agents the list shows no machine and whether it is online`);
	} else await page.locator('[data-machine="machine-a"][data-link="online"]').waitFor({ timeout: 60_000 });

	if (!startsAgent) {
		// The joined machine went offline during the first browser's run.
		await step(name, "an offline machine shows as offline", async () => {
			const t0 = Date.now();
			await page.locator('[data-machine="machine-b"][data-link="offline"]').waitFor({ timeout: 30_000 });
			check(true, `${name}: machine-b, down before this page loaded, shows offline after ${Date.now() - t0} ms`);
			const slot = await page.locator('[data-machine="machine-b"]').innerText();
			check(slot.includes("Cannot reach machine-b"), `${name}: the offline machine says it cannot be reached (${JSON.stringify(slot)})`);
		});
	}

	// Start an agent from the app and follow its boot to the terminal.
	await step(name, "new agent", async () => {
		await page.getByRole("button", { name: /^(New agent|Start an agent)/ }).filter({ visible: true }).first().click();
		await page.getByLabel("Repository").waitFor();
		const other = page.getByRole("radio", { name: /^machine-b/ });
		if (!startsAgent) check(await other.isDisabled(), `${name}: an offline machine cannot be picked for a new agent (${await other.innerText()})`);
		await layout(page, name, "new agent");
		if (!startsAgent) {
			await reloadOn(page, name, "New agent");
			return;
		}
		await page.getByRole("radio", { name: /^machine-a/ }).click();
		await page.getByLabel("Repository").fill("https://github.com/octocat/Hello-World");
		await page.getByRole("button", { name: /^Any command/ }).click();
		await page.getByLabel("Command", { exact: true }).fill(COMMAND);
		await page.getByLabel("Prompt").fill(PROMPT);
		await page.getByLabel("Credentials").waitFor({ timeout: 30_000 }).catch(() => {});
		const t0 = Date.now();
		await page.getByRole("button", { name: /^Start agent/ }).click();
		await page.getByText("Setting up the sandbox").waitFor({ timeout: 30_000 });
		const seen = [];
		const poll = setInterval(async () => {
			const d = await page.locator(".boot-detail").innerText().catch(() => null);
			if (d && seen.at(-1) !== d) seen.push(d);
		}, 150);
		await layout(page, name, "boot checklist");
		await page.screenshot({ path: `${shots}/flows-${name}-boot.png` });
		await page.getByTestId("terminal").waitFor({ timeout: 180_000 });
		clearInterval(poll);
		const toTerm = Date.now() - t0;
		check(true, `${name}: Start agent to the terminal in ${toTerm} ms; boot showed ${JSON.stringify(seen)}`);
		const at = seen.map((d) => ["Creating", "Building", "Booting", "Preparing", "Starting"].findIndex((w) => d.startsWith(w)));
		check(at.every((v, i) => i === 0 || v >= at[i - 1]), `${name}: the boot checklist only moves forward (${JSON.stringify(seen)})`);
		await waitTerm(page, "flows-ready", 60_000);
		check(true, `${name}: the new agent's output reaches the terminal`);
	});

	if (!startsAgent) await step(name, "open the agent", () => openAgent(page));

	// The terminal's grid fits inside its padded box: no text under the right edge.
	await step(name, "terminal fits its box", async () => {
		const fit = await page.evaluate(() => {
			const box = document.querySelector(".xterm").getBoundingClientRect();
			const grid = document.querySelector(".xterm-screen").getBoundingClientRect();
			return { box: Math.round(box.right), grid: Math.round(grid.right) };
		});
		check(fit.grid <= fit.box, `${name}: the terminal grid ends inside its box (grid ${fit.grid}, box ${fit.box})`);
	});

	// The terminal's keys reach the agent as the bytes a keyboard sends.
	await step(name, "terminal keys", async () => {
		// Desktops type into the terminal; the key bar is for phones.
		if (!(await page.getByRole("navigation", { name: "Terminal keys" }).isVisible())) return note(`${name}: no key bar on a desktop`);
		// A phone's row has Ctrl, which holds for the next key typed (ctrl then c is ^C); a tablet's has ^C itself.
		const phoneRow = await page.getByRole("navigation", { name: "Terminal keys" }).getByRole("button", { name: "Control", exact: true }).isVisible();
		const want = { Escape: "1b", Tab: "09", [phoneRow ? "Control" : "Control C"]: "03", Up: "1b5b41", Down: "1b5b42", Left: "1b5b44", Right: "1b5b43", Enter: "0d" };
		for (const [key, hex] of Object.entries(want)) {
			const before = (await termText(page)).split(`key=${hex}`).length;
			await page.getByRole("navigation", { name: "Terminal keys" }).getByRole("button", { name: key, exact: true }).click();
			if (key === "Control") await page.keyboard.type("c");
			const ok = await page
				.waitForFunction(([h, n]) => (document.querySelector(".xterm-rows")?.textContent ?? "").split(`key=${h}`).length > n, [hex, before], { timeout: 10_000 })
				.then(() => true)
				.catch(() => false);
			check(ok, `${name}: the ${key} key sends ${hex}`);
		}
		const status = await page.locator(".page-bar .term-title .visually-hidden").innerText();
		note(`${name}: terminal status reads ${JSON.stringify(status)}`);
	});

	// The port strip: every served port, laid out within the bar.
	await step(name, "ports", async () => {
		// A phone and the side panel list ports; a phone's header chip opens its list.
		const port = (p) => page.getByRole("button", { name: new RegExp(`^Open port ${p}\\b`) }).first();
		const chip = page.locator(".port-chip");
		if (await chip.isVisible()) await chip.click();
		for (const p of [3000, 5173, 8000]) await port(p).waitFor({ timeout: 30_000 });
		check(true, `${name}: the bar lists ports 3000, 5173 and 8000`);
		await layout(page, name, "terminal with three ports");
		const bar = await page.evaluate(() => {
			const title = document.querySelector(".term-title-text").getBoundingClientRect();
			const strip = (document.querySelector(".term-ports, .port-sheet, .dock") ?? document.body).getBoundingClientRect();
			const hidden = [...document.querySelectorAll('[aria-label^="Open port"]')].filter((b) => {
				const r = b.getBoundingClientRect();
				return r.left < strip.left - 1 || r.right > strip.right + 1;
			});
			return { title: Math.round(title.width), hidden: hidden.map((b) => b.textContent) };
		});
		check(bar.title >= 60 && bar.hidden.length === 0, `${name}: with three ports the bar keeps the title readable (${bar.title} px) and shows every port (hidden: ${JSON.stringify(bar.hidden)})`);
		await page.screenshot({ path: `${shots}/flows-${name}-ports.png` });
		const [preview] = await Promise.all([ctx.waitForEvent("page"), port(5173).click()]);
		await preview.waitForFunction(() => document.title.startsWith("Directory listing"), null, { timeout: 60_000 });
		check(true, `${name}: tapping :5173 opens the sandbox's server on the preview origin (${new URL(preview.url()).origin})`);
		await preview.close();
	});

	// The menu: opens, closes with Escape and with a tap outside.
	await step(name, "menu", async () => {
		await page.getByRole("button", { name: "More", exact: true }).click();
		await page.getByRole("menu").waitFor();
		const items = await page.getByRole("menuitem").allInnerTexts();
		check(items.length === 4, `${name}: the menu has Changes, Browser, Resize and Sandbox settings (${JSON.stringify(items.map((t) => t.split("\n")[0]))})`);
		await layout(page, name, "terminal menu");
		await page.keyboard.press("Escape");
		await page.getByRole("menu").waitFor({ state: "detached", timeout: 5_000 });
		check(true, `${name}: Escape closes the menu`);
		await page.getByRole("button", { name: "More", exact: true }).click();
		await page.getByRole("menu").waitFor();
		await page.mouse.click(10, (device.viewport?.height ?? 800) / 3);
		await page.getByRole("menu").waitFor({ state: "detached", timeout: 5_000 });
		check(true, `${name}: a tap outside closes the menu`);
	});

	await step(name, "reload on the terminal", async () => {
		await reloadOn(page, name, "terminal");
		if ((await screenName(page)) !== "terminal") await openAgent(page);
	});

	// Changes on a repository with real changes, and one file's diff.
	await step(name, "changes and diff", async () => {
		await openMenuItem(page, "Changes and commits");
		await page.locator('[data-file="README"]').waitFor({ timeout: 30_000 });
		const sync = await page.locator(".ch-sync").first().innerText();
		check(/\d commits? to push/.test(sync), `${name}: Changes says the commit is not pushed (${JSON.stringify(sync)})`);
		const files = await page.locator("[data-file]").evaluateAll((els) => els.map((e) => e.getAttribute("data-file")));
		check(files.includes("README") && files.includes("app.py"), `${name}: Changes lists README and app.py (${JSON.stringify(files)})`);
		const commits = await page.locator(".ch-project").innerText();
		check(commits.includes("Say hello from flows"), `${name}: the agent's commit is listed`);
		await layout(page, name, "changes");
		await page.screenshot({ path: `${shots}/flows-${name}-changes.png`, fullPage: true });
		await page.locator('[data-file="README"]').click();
		await page.locator(".ch-code").waitFor({ timeout: 30_000 });
		const diff = await page.locator(".ch-code").innerText();
		check(diff.includes("more"), `${name}: README's diff shows the added line`);
		await layout(page, name, "diff");
		await page.screenshot({ path: `${shots}/flows-${name}-diff.png` });
		await page.locator(".page-back").click();
		await page.locator('[data-file="README"]').waitFor();
		await reloadOn(page, name, "changes");
	});

	// Resizing in settings: the machine says it applies live, and the agent keeps its terminal.
	await step(name, "settings resize", async () => {
		await openAgent(page);
		await openMenuItem(page, "Sandbox settings");
		await page.getByRole("heading", { name: "Resources" }).waitFor();
		await page.locator(".resize-row").first().waitFor({ timeout: 30_000 });
		await layout(page, name, "settings");
		const cpus = Number(await page.locator("#resize-cpus").inputValue());
		const next = cpus === 1 ? 2 : 1;
		await page.locator("#resize-cpus").focus();
		await page.keyboard.press(next > cpus ? "ArrowRight" : "ArrowLeft");
		await page.locator(".resize-summary:not(.pending)", { hasText: "Applies live" }).waitFor({ timeout: 30_000 });
		check(true, `${name}: the panel says a CPU change applies live before Apply`);
		await page.screenshot({ path: `${shots}/flows-${name}-resize.png` });
		const t0 = Date.now();
		await page.getByRole("button", { name: "Resize", exact: true }).click();
		await page.locator(".toast", { hasText: "the agents kept running" }).waitFor({ timeout: 30_000 });
		check(true, `${name}: the CPU change applied live in ${Date.now() - t0} ms`);
		await page.waitForFunction((n) => document.querySelector("#resize-cpus")?.value === String(n) && !document.querySelector(".resize-was"), next, { timeout: 30_000 });
		check(true, `${name}: the panel shows ${next} CPUs as the sandbox's size`);
		check((await page.locator(".banner", { hasText: "Restarting" }).count()) === 0, `${name}: nothing restarted`);
		await reloadOn(page, name, "Sandbox");
		await openAgent(page);
		const banner = await page.locator(".term-banner").count();
		check(banner === 0, `${name}: the terminal is still connected after the resize`);
	});

	// The sandbox's browser shows the sandbox's own server.
	await step(name, "browser", async () => {
		await openMenuItem(page, "Open the sandbox's browser");
		const start = page.getByRole("button", { name: "Start the browser" });
		await Promise.race([start.waitFor({ timeout: 15_000 }), page.getByTestId("screen").waitFor({ timeout: 15_000 })]).catch(() => {});
		if (await start.isVisible().catch(() => false)) await start.click();
		await page.getByTestId("screen").waitFor({ timeout: 90_000 });
		await page.getByLabel("Address").fill("localhost:3000");
		await page.getByRole("button", { name: "Go" }).click();
		await page.locator(".page-bar-note", { hasText: "Directory listing" }).waitFor({ timeout: 30_000 });
		check(true, `${name}: the sandbox's browser opens the sandbox's server`);
		await layout(page, name, "browser");
		await reloadOn(page, name, "browser");
	});

	// Agent defaults: identity, a skill removed, learning switched on and off, the editor.
	await step(name, "profile", async () => {
		await page.goto(home());
		await settings(page, "agent-defaults");
		await page.getByLabel("Name", { exact: true }).waitFor({ timeout: 30_000 });
		await page.getByLabel("Name", { exact: true }).fill(`Bob ${name}`);
		await page.getByLabel("Email", { exact: true }).fill("bob@example.com");
		await page.getByRole("button", { name: "Save", exact: true }).first().click();
		await page.waitForFunction((n) => document.querySelector(".identity-now strong")?.textContent === n, `Bob ${name} <bob@example.com>`);
		const skill = page.getByRole("button", { name: /^Remove the .* skill/ }).first();
		if (await skill.count()) {
			const label = await skill.getAttribute("aria-label");
			// The first press asks; the second removes it.
			await skill.click();
			await page.getByRole("button", { name: `${label}: press again to confirm` }).click();
			await page.getByRole("button", { name: label, exact: true }).waitFor({ state: "detached", timeout: 30_000 });
			check(true, `${name}: ${label} works`);
		} else note(`${name}: no skill left to remove`);
		const learn = page.getByLabel("Learn memory from agents");
		const was = await learn.isChecked();
		await learn.click();
		await page.waitForFunction((w) => document.querySelector('[aria-label="Learn memory from agents"]')?.checked === !w, was, { timeout: 30_000 });
		await learn.click();
		await page.waitForFunction((w) => document.querySelector('[aria-label="Learn memory from agents"]')?.checked === w, was, { timeout: 30_000 });
		check(true, `${name}: the learning switch turns on and off`);
		await layout(page, name, "profile");
		await reloadOn(page, name, "Agent defaults");
		await page.goto(home());
		await settings(page, "agent-defaults");
		await page.getByLabel("Name", { exact: true }).waitFor({ timeout: 30_000 });
		check((await page.getByLabel("Name", { exact: true }).inputValue()) === `Bob ${name}`, `${name}: the identity edit is saved`);
		await page.getByRole("button", { name: "Edit Codex instructions" }).click();
		await page.getByLabel("Contents of AGENTS.md").fill(`From ${name}.`);
		await layout(page, name, "profile editor");
		await page.getByRole("button", { name: "Save", exact: true }).click();
		await page.getByRole("button", { name: "Edit Codex instructions" }).waitFor({ timeout: 30_000 });
		check(true, `${name}: AGENTS.md saves from the editor`);
	});

	// Notifications: switched on from Settings > Notifications only; what its button does in this browser.
	await step(name, "notifications", async () => {
		await page.goto(home());
		await page.locator("[data-agent]").first().waitFor({ timeout: 60_000 });
		check((await page.getByText("Notify me when an agent needs input").count()) === 0, `${name}: no notifications prompt on the list`);
		await page.goto(new URL("settings/notifications", APP).href);
		const prompt = page.getByRole("button", { name: "Show push notifications here" });
		if (!(await prompt.count())) return note(`${name}: push is already on, or not offered, in Settings > Notifications`);
		if (browserType === chromium) await ctx.grantPermissions(["notifications"], { origin: APP });
		await prompt.click();
		await page.waitForTimeout(4000);
		const left = await prompt.count();
		const err = await page.locator(".error-text").first().innerText().catch(() => "");
		note(`${name}: after Notify me, prompt ${left ? "still shown" : "gone"}${err ? `, error ${JSON.stringify(err)}` : ""}`);
		await layout(page, name, "notifications prompt");
		await page.screenshot({ path: `${shots}/flows-${name}-notify.png` });
	});

	// A machine that stops answering shows as offline while the page is open.
	if (startsAgent)
		await step(name, "offline machine", async () => {
			await page.goto(home());
			await page.locator('[data-machine="machine-b"][data-link="online"]').waitFor({ timeout: 60_000 });
			writeFileSync(offlineFlag, "stop");
			const t0 = Date.now();
			await page.locator('[data-machine="machine-b"][data-link="offline"]').waitFor({ timeout: 90_000 });
			check(true, `${name}: machine-b shows offline ${Date.now() - t0} ms after it stopped`);
			await layout(page, name, "list with an offline machine");
			await page.screenshot({ path: `${shots}/flows-${name}-offline.png`, fullPage: true });
		});

	await step(name, "reload on the list", () => reloadOn(page, name, "list"));
	await browser.close();
}

let current = null;
try {
	await run(webkit, devices["iPhone 15"], "iphone-webkit", true);
	await run(chromium, { viewport: { width: 1280, height: 800 } }, "desktop-chromium", false);
} catch (e) {
	failures.push(String(e));
	console.log("FAIL", String(e.message ?? e).split("\n")[0]);
	if (current) {
		console.log("page text:", (await current.evaluate(() => document.body.innerText).catch(() => "?")).slice(0, 1500));
		await current.screenshot({ path: `${shots}/flows-failure.png` }).catch(() => {});
	}
}
console.log(failures.length ? `${failures.length} failures` : "all flow checks passed");
process.exit(failures.length ? 1 : 0);
