// Screenshots of every screen from the demo data (?demo=...), on iPhone and
// desktop, light and dark. Usage: node design-shots.mjs <base-url> <out-dir>
import { chromium, webkit, devices } from "playwright";
import { profile, settings } from "./settings-nav.mjs";


const [base, out] = process.argv.slice(2);
const variants = [
	{ name: "iphone-light", type: webkit, device: devices["iPhone 15"], scheme: "light" },
	{ name: "iphone-dark", type: webkit, device: devices["iPhone 15"], scheme: "dark" },
	{ name: "desktop-light", type: chromium, device: { viewport: { width: 1280, height: 860 } }, scheme: "light" },
	{ name: "desktop-dark", type: chromium, device: { viewport: { width: 1280, height: 860 } }, scheme: "dark" },
];
const only = process.env.ONLY ? process.env.ONLY.split(",") : null;
const want = (...names) => !only || names.some((n) => only.includes(n));

async function shot(page, v, screen, full = false) {
	if (only && !only.includes(screen)) return;
	await page.waitForTimeout(600);
	await page.screenshot({ path: `${out}/${v.name}-${screen}.png`, fullPage: full });
	console.log(`ok ${v.name} ${screen}`);
}

const failures = [];

/** Agent rows and stops whose boxes cover part of another, after motion settles. */
async function overlappingCards(page) {
	await page.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {}))));
	return page.evaluate(() => {
		const cards = [...document.querySelectorAll("[data-agent], [data-stop]")].map((b) => b.closest(".card") ?? b);
		const boxes = cards.map((c) => c.getBoundingClientRect());
		const out = [];
		for (let i = 0; i < boxes.length; i++)
			for (let j = i + 1; j < boxes.length; j++) {
				const [a, b] = [boxes[i], boxes[j]];
				const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
				const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
				if (w > 1 && h > 1) out.push(`${cards[i].textContent.trim().slice(0, 30)} / ${cards[j].textContent.trim().slice(0, 30)} overlap by ${Math.round(h)}px`);
			}
		return out;
	});
}

async function noOverlap(page, v, screen) {
	const o = await overlappingCards(page);
	if (o.length) failures.push(`${v.name} ${screen}: ${o.join("; ")}`);
	console.log(`${o.length ? "FAIL" : "ok  "} ${v.name} ${screen}: cards do not overlap ${o.length ? JSON.stringify(o) : ""}`);
}

for (const v of variants) {
	const browser = await v.type.launch();
	const ctx = await browser.newContext({ ...v.device, colorScheme: v.scheme });
	const page = await ctx.newPage();
	page.on("pageerror", (e) => console.log(`[${v.name}] page error: ${e.message}`));
	const go = async (scenario) => {
		await page.goto(`${base}/?demo=${scenario}`);
		await page.waitForLoadState("networkidle");
	};
	try {
		await go("signin");
		await shot(page, v, "signin");
		await go("broken");
		await shot(page, v, "error");
		await go("empty");
		await shot(page, v, "empty");
		await go("offline");
		await shot(page, v, "offline", true);

		if (want("offline")) await noOverlap(page, v, "offline");

		await go("loading");
		await shot(page, v, "loading");
		// LAN-open: the machine named by its address while it connects, then out of reach.
		await go("lan");
		await shot(page, v, "lan");
		await go("lan-offline");
		await shot(page, v, "lan-offline");
		await go("states");
		await page.locator("[data-agent]").first().waitFor();
		await shot(page, v, "states", true);
		await noOverlap(page, v, "states");

		await go("agents");
		await page.locator("[data-agent]").first().waitFor();
		await shot(page, v, "agents");
		await noOverlap(page, v, "agents");
		if (!only || only.includes("agents-presets")) {
			await page.locator('[data-agent="f4a5b6c7:0"]').evaluate((e) => e.scrollIntoView({ block: "center" }));
			await shot(page, v, "agents-presets");
			await page.evaluate(() => window.scrollTo(0, 0));
		}

		// The jump palette and shortcuts are for desktops.
		if (v.name.startsWith("desktop") && (!only || only.includes("palette"))) {
			await page.keyboard.press("Control+k");
			await page.getByRole("dialog", { name: "Jump to an agent or action" }).waitFor();
			await page.keyboard.type("hap");
			await shot(page, v, "palette");
			await page.keyboard.press("Escape");
		}

		// The terminal in every state: starting, failed, exited with an error, connecting.
		for (const [screen, scenario, agent] of [
			["terminal-starting", "states", "b5c6d7e8:0"],
			["terminal-failed", "states", "f1a2b3c4:0"],
			["terminal-exited", "states", "d9e0f1a2:0"],
			["terminal-connecting", "states&term=connecting", "e5f6a7b8:0"],
			["terminal-finished", "states", "e7f8a9b0:0"],
			["terminal-dropped", "states&term=dropped", "e5f6a7b8:0"],
		])
			if (!only || only.includes(screen)) {
				await go(scenario);
				await page.locator(`[data-agent="${agent}"]`).click();
				if (screen === "terminal-exited" || screen === "terminal-dropped") await page.locator(".term-banner.bad").waitFor();
				if (screen === "terminal-finished") await page.locator(".term-banner.ok").waitFor();
				await shot(page, v, screen);
				// Keys reach only a live terminal: none while it starts, after it failed or once the agent exited.
				if (!["terminal-connecting", "terminal-dropped"].includes(screen) && (await page.getByRole("navigation", { name: "Terminal keys" }).count())) failures.push(`${v.name} ${screen}: the terminal keys show with no live terminal`);
				if (screen === "terminal-connecting" && !v.name.startsWith("desktop") && !(await page.getByRole("navigation", { name: "Terminal keys" }).isVisible())) failures.push(`${v.name} ${screen}: no terminal keys on a phone`);
			}
		// Ports and the browser on the agent screen, in every state the demo has.
		const desk = v.name.startsWith("desktop");
		const agentScreen = async (scenario, agent) => {
			await go(scenario);
			await page.locator(`[data-agent="${agent}"]`).click();
			await page.getByTestId("terminal").waitFor();
		};
		if (want("agent-ports", "agent-ports-sheet")) {
			await agentScreen("agents", "e5f6a7b8:0");
			await page.locator('[data-port="3000"]').waitFor();
			if (desk) await page.locator(".chrome-live").waitFor();
			await shot(page, v, "agent-ports");
			if (!desk && want("agent-ports-sheet")) {
				await page.getByRole("button", { name: "All ports and the browser" }).click();
				await page.locator(".chrome-live").waitFor();
				await shot(page, v, "agent-ports-sheet");
			}
		}
		if (!desk && want("agent-sheet")) {
			await agentScreen("agents&preview=lan", "e5f6a7b8:0");
			await page.getByRole("button", { name: "All ports and the browser" }).click();
			await page.locator(".chrome-live").waitFor();
			await shot(page, v, "agent-sheet");
		}
		if (want("agent-noports")) {
			await agentScreen("agents", "a1b2c3d4:0");
			await shot(page, v, "agent-noports");
		}
		if (want("agent-ports-many")) {
			await agentScreen("states", "e5f6a7b8:0");
			await shot(page, v, "agent-ports-many");
		}
		if (want("agent-ports-live")) {
			await agentScreen("agents&ports=live", "e5f6a7b8:0");
			await page.locator(".is-closed").first().waitFor();
			await shot(page, v, "agent-ports-live");
		}
		if (want("agent-ports-fail", "agent-ports-lan")) {
			await agentScreen("agents&preview=lan-fail", "e5f6a7b8:0");
			if (!desk) await page.getByRole("button", { name: "All ports and the browser" }).click();
			const opened = ctx.waitForEvent("page", { timeout: 5_000 }).catch(() => null);
			await page.getByRole("button", { name: "Open port 3000 in a new tab" }).click();
			await page.locator(".port-error").first().waitFor();
			(await opened)?.close();
			await shot(page, v, "agent-ports-fail");
		}
		if (want("agent-browser")) {
			await agentScreen("agents", "e5f6a7b8:0");
			await page.getByRole("button", { name: desk ? /^Open the sandbox's browser/ : /^Sandbox browser/ }).click();
			await page.getByTestId("screen").waitFor();
			await shot(page, v, "agent-browser");
		}
		if (want("agent-browser-off")) {
			await agentScreen("agents", "a1b2c3d4:0");
			await page.getByRole("button", { name: "More" }).click();
			await page.getByRole("menuitem", { name: "Open the sandbox's browser" }).click();
			await page.locator(".browser-off").waitFor();
			await shot(page, v, "agent-browser-off");
		}
		// The phone without a preview domain: the network line under the rail, and a failed open.
		if (!desk && want("agent-rail-lan")) {
			await agentScreen("agents&preview=lan", "e5f6a7b8:0");
			await page.locator(".rail-note").waitFor();
			await shot(page, v, "agent-rail-lan");
		}
		// A failed open from the rail: the machine out of reach, then a server that did not answer.
		for (const [screen, preview] of [
			["agent-rail-lan-fail", "lan-unreachable"],
			["agent-noanswer-fail", "lan-fail"],
		])
			if (!desk && want(screen)) {
				await agentScreen(`agents&preview=${preview}`, "e5f6a7b8:0");
				const opened = ctx.waitForEvent("page", { timeout: 5_000 }).catch(() => null);
				await page.locator('[data-port="3000"]').click();
				await page.locator(".rail-error").waitFor();
				(await opened)?.close();
				await shot(page, v, screen);
			}
		// Keyboard focus: a Tab first, so the browser shows focus as it would for a keyboard.
		const focusOn = async (selector) => {
			await page.keyboard.press("Tab");
			await page.locator(selector).first().focus();
		};
		if (desk && want("agent-focus")) {
			await agentScreen("agents", "e5f6a7b8:0");
			await page.locator(".chrome-live").waitFor();
			await focusOn(".chrome-card");
			await shot(page, v, "agent-focus");
		}
		if (!desk && want("agent-focus", "agent-focus-sheet")) {
			await agentScreen("agents", "e5f6a7b8:0");
			await focusOn(".rail-all");
			await shot(page, v, "agent-focus");
			await page.locator(".rail-all").click();
			await page.locator(".chrome-live").waitFor();
			await focusOn(".port-sheet .port-row-act");
			await shot(page, v, "agent-focus-sheet");
		}
		// The sheet with Chrome off, and the measured targets at 390 wide.
		if (!desk && want("agent-browser-off-sheet")) {
			await page.setViewportSize({ width: 390, height: 844 });
			await agentScreen("agents", "a1b2c3d4:0");
			await page.locator(".rail-all").click();
			await page.locator(".chrome-start").waitFor();
			await shot(page, v, "agent-browser-off-sheet");
			const box = (s) => page.locator(s).first().evaluate((e) => { const r = e.getBoundingClientRect(); return `${Math.round(r.width)}x${Math.round(r.height)}`; });
			console.log(`measure ${v.name} 390 wide: .chrome-start ${await box(".chrome-start")}, .rail-all ${await box(".rail-all")}`);
			await page.locator(".port-sheet .icon-btn").click();
			await agentScreen("agents", "e5f6a7b8:0");
			await page.locator(".rail-all").click();
			await page.locator(".port-sheet .port-row-act").first().waitFor();
			console.log(`measure ${v.name} 390 wide: .port-row-act ${await box(".port-sheet .port-row-act")}, .port-row-main ${await box(".port-sheet .port-row-main")}, .rail-port ${await box(".rail-port")}`);
			await page.setViewportSize(v.device.viewport);
		}

		// Resizing from the agent screen: live, a restart, shared CPUs, an older machine.
		const resizeSheet = async (agent) => {
			await agentScreen("agents", agent);
			await page.getByRole("button", { name: "More" }).click();
			await page.getByRole("menuitem", { name: "Resize the sandbox" }).click();
			await page.getByRole("dialog", { name: /^Resize/ }).waitFor();
		};
		const verdictSays = (text) => page.locator(".resize-summary:not(.pending)", { hasText: text }).waitFor();
		if (want("resize-live")) {
			await resizeSheet("e5f6a7b8:0");
			const pick = (group, name) => page.getByRole("group", { name: group }).getByRole("button", { name, exact: true }).click();
			await pick("CPUs sizes", "4 CPUs");
			await pick("Memory sizes", "8 GB");
			await pick("Disk sizes", "8 GB");
			await verdictSays("Applies live");
			await shot(page, v, "resize-live");
		}
		if (want("resize-restart")) {
			await resizeSheet("a1b2c3d4:0");
			await page.getByRole("radiogroup", { name: "CPUs sizes" }).getByRole("radio", { name: "4 CPUs" }).click();
			await page.getByRole("button", { name: /^More about .* memory$/ }).click();
			await verdictSays("Restarts the sandbox");
			await shot(page, v, "resize-restart");
		}
		if (want("resize-shared", "resize-focus")) {
			await resizeSheet("e5f6a7b8:0");
			await page.keyboard.press("Tab");
			await page.locator("#resize-cpus").focus();
			await page.keyboard.press("End");
			await verdictSays("Applies live");
			await page.locator(".resize-warnings").waitFor();
			await shot(page, v, "resize-shared");
		}
		if (want("resize-older")) {
			await resizeSheet("a3b4c5d6:0");
			await page.locator(".resize-note").waitFor();
			await shot(page, v, "resize-older");
		}
		if (want("resize-settings")) {
			await agentScreen("agents", "e5f6a7b8:0");
			await page.getByRole("button", { name: "More" }).click();
			await page.getByRole("menuitem", { name: "Sandbox settings" }).click();
			await page.locator(".resize-row").first().waitFor();
			await page.getByRole("heading", { name: "Resources" }).scrollIntoViewIfNeeded();
			await page.getByRole("radiogroup", { name: "Memory sizes" }).getByRole("radio", { name: "4 GB" }).click();
			await verdictSays("Applies live");
			await shot(page, v, "resize-settings");
		}

		await go("agents");
		await page.locator("[data-agent]").first().waitFor();

		await page.getByRole("button", { name: "New agent" }).first().click();
		await page.getByLabel("Repository").fill("https://github.com/octocat/Hello-World");
		await page.getByLabel("Prompt").fill("Add a CONTRIBUTING guide and link it from the README");
		await shot(page, v, "new-agent");
		await page.getByRole("button", { name: "Start agent" }).click();
		await page.waitForTimeout(1300);
		await shot(page, v, "boot");

		// An agent installed on first start: its warning before Start, then the install step.
		if (!only || ["new-agent-warning", "new-agent-noprompt", "boot-install"].some((s) => only.includes(s))) {
			await go("agents");
			await page.locator("[data-agent]").first().waitFor();
			await page.getByRole("button", { name: "New agent" }).first().click();
			await page.getByRole("button", { name: /^Kimi Code/ }).click();
			await page.locator("#prompt-hint").scrollIntoViewIfNeeded();
			await shot(page, v, "new-agent-noprompt");
			await page.locator(".install-note.warn").scrollIntoViewIfNeeded();
			await shot(page, v, "new-agent-warning");
			// Antigravity is in the base image: no warning on the form.
			await page.getByRole("button", { name: /^Google Antigravity/ }).click();
			await page.getByLabel("Prompt").fill("Add pagination to every list endpoint");
			await page.getByRole("button", { name: "Start agent" }).click();
			await page.getByText("Installing Google Antigravity").first().waitFor();
			await shot(page, v, "boot-install");
		}

		// New agent in every other state: one machine, the machine picker, a slow,
		// older or failing machine, presets that cannot start, a bad address, Any command.
		const newAgent = async (scenario) => {
			await go(scenario);
			await page.getByRole("button", { name: /^(New agent|Start an agent)/ }).filter({ visible: true }).first().click();
			await page.locator("#new-agent").waitFor();
		};
		if (want("new-agent-one")) {
			await newAgent("empty");
			await page.locator(".choices").waitFor();
			await shot(page, v, "new-agent-one");
		}
		if (want("new-agent-machines")) {
			await newAgent("agents");
			const fold = page.getByRole("button", { name: /^Machine/ });
			if ((await fold.getAttribute("aria-expanded")) === "false") await fold.click();
			await page.getByRole("radiogroup", { name: "Machine" }).getByRole("radio", { name: "studio", exact: true }).click();
			await page.locator(".choices").waitFor();
			await focusOn('[role="radiogroup"][aria-label="Machine"] [aria-checked="true"]');
			await shot(page, v, "new-agent-machines");
		}
		if (want("new-agent-slow")) {
			await newAgent("agents&newagent=slow");
			await shot(page, v, "new-agent-slow");
		}
		if (want("new-agent-older")) {
			await newAgent("agents&newagent=older");
			await page.locator(".choices").waitFor();
			await page.getByRole("button", { name: /^Any command/ }).click();
			await shot(page, v, "new-agent-older", true);
		}
		if (want("new-agent-notready")) {
			await newAgent("agents&newagent=notready");
			await page.locator(".choices").waitFor();
			await page.locator(".choice[aria-disabled=\"true\"]").first().scrollIntoViewIfNeeded();
			await shot(page, v, "new-agent-notready");
		}
		if (want("new-agent-invalid")) {
			await newAgent("agents");
			await page.getByLabel("Repository").fill("github.com/octocat/Hello-World");
			await page.getByLabel("Prompt").fill("Add a CONTRIBUTING guide");
			await page.getByLabel("Repository").focus();
			await shot(page, v, "new-agent-invalid");
		}
		if (want("new-agent-error")) {
			await newAgent("agents&newagent=fail");
			await page.getByLabel("Prompt").fill("Add a CONTRIBUTING guide and link it from the README");
			await page.getByRole("button", { name: "Start agent" }).click();
			await page.locator(".start-error").waitFor();
			await shot(page, v, "new-agent-error");
		}
		if (want("boot-failed")) {
			await newAgent("agents&newagent=bootfail");
			await page.getByLabel("Repository").fill("https://github.com/octocat/Hello-World");
			await page.getByLabel("Prompt").fill("Add a CONTRIBUTING guide and link it from the README");
			await page.getByRole("button", { name: "Start agent" }).click();
			await page.locator(".boot-state.failed").waitFor();
			await shot(page, v, "boot-failed");
		}
		// A long machine name, a long repository list and a long command.
		if (want("new-agent-long")) {
			await newAgent("agents");
			await page.getByLabel("Repository").fill("https://github.com/example-org/a-repository-with-a-very-long-name-for-testing-wrapping https://gitlab.example.com/group/subgroup/another-project");
			await page.getByRole("button", { name: /^Any command/ }).click();
			await page.getByLabel("Command").fill("aider --model sonnet --yes-always --no-auto-commits --read CONVENTIONS.md");
			await shot(page, v, "new-agent-long", true);
		}

		await go("agents");
		await page.locator(".needs-band [data-agent]").first().click();
		await page.waitForFunction(() => document.querySelector(".xterm-rows")?.textContent.includes("staging"), null, { timeout: 15_000 });
		await shot(page, v, "terminal");
		await page.getByRole("button", { name: "More" }).click();
		await shot(page, v, "terminal-menu");
		await page.getByRole("menuitem", { name: "Changes and commits" }).click();
		await page.locator("[data-file]").first().waitFor();
		await shot(page, v, "changes", true);
		await page.locator("[data-file]").nth(1).click();
		await page.locator(".ch-code").waitFor();
		await shot(page, v, "diff");

		// Stopping an agent and stopping or deleting its sandbox, from the More menu.
		const lifecycle = async (scenario, agent = null) => {
			await go(scenario);
			await page.locator(agent ? `[data-agent="${agent}"]` : ".needs-band [data-agent]").first().click();
			await page.getByRole("button", { name: "More" }).click();
		};
		const twice = async (first, second) => {
			await page.getByRole("menuitem", { name: first }).click();
			await page.getByRole("menuitem", { name: second }).click();
		};
		if (want("lifecycle-delete-armed")) {
			await lifecycle("agents");
			await page.getByRole("menuitem", { name: /^Delete sandbox/ }).click();
			await page.locator(".lc-item.lossy").waitFor();
			await shot(page, v, "lifecycle-delete-armed");
		}
		if (want("lifecycle-stopping")) {
			await lifecycle("agents&lifecycle=slow");
			await twice(/^Stop agent/, /^Press again to stop/);
			await page.getByRole("button", { name: "More" }).click();
			await page.locator(".lc-item[aria-busy]").waitFor();
			await shot(page, v, "lifecycle-stopping");
		}
		if (want("lifecycle-stopped")) {
			await lifecycle("agents");
			await twice(/^Stop agent/, /^Press again to stop/);
			await page.locator(".term-banner.ok").waitFor();
			await shot(page, v, "lifecycle-stopped");
		}
		if (want("lifecycle-failed")) {
			await lifecycle("agents&lifecycle=fail");
			await twice(/^Stop agent/, /^Press again to stop/);
			await page.locator(".toast.bad").waitFor();
			await shot(page, v, "lifecycle-failed");
		}
		if (want("lifecycle-sandbox-stopped")) {
			await lifecycle("agents");
			await page.getByRole("menuitem", { name: /^Stop sandbox/ }).click();
			await page.locator(".boot-state.stopped").waitFor();
			await shot(page, v, "lifecycle-sandbox-stopped");
		}
		if (want("lifecycle-deleted")) {
			await lifecycle("agents");
			await twice(/^Delete sandbox/, /^Press again to delete/);
			await page.locator(".list-screen").waitFor();
			await page.locator(".toast.ok").waitFor();
			await shot(page, v, "lifecycle-deleted");
		}
		if (want("lifecycle-offline")) {
			await lifecycle("offline", "a3b4c5d6:0");
			await page.locator(".lc-item:disabled").first().waitFor();
			await shot(page, v, "lifecycle-offline");
		}

		// Every state of Changes, from &changes=<state> in the demo.
		const changes = async (state, wait = "[data-file]") => {
			await go(`agents&changes=${state}`);
			await page.locator(".needs-band [data-agent]").first().click();
			await page.getByRole("button", { name: "More" }).click();
			await page.getByRole("menuitem", { name: "Changes and commits" }).click();
			if (wait) await page.locator(wait).first().waitFor();
		};
		const file = async (path) => {
			await page.locator(`[data-file="${path}"]`).click();
			await page.locator(".ch-code, .ch-state").first().waitFor();
		};
		for (const [state, wait] of [
			["loading", null],
			["error", ".ch-state"],
			["nogit", ".ch-state"],
			["clean", ".ch-clean"],
			["diverged", "[data-file]"],
			["behind", ".ch-clean"],
			["noupstream", "[data-file]"],
			["detached", "[data-file]"],
			["many", "[data-file]"],
		])
			if (want(`changes-${state}`)) {
				await changes(state, wait);
				await shot(page, v, `changes-${state}`, state !== "loading");
			}
		// A refresh that failed after a good read: the list stays, under a notice.
		if (want("changes-stale")) {
			await changes("stale");
			await page.getByRole("button", { name: "Refresh" }).click();
			await page.locator(".ch-stale").waitFor();
			await shot(page, v, "changes-stale");
		}
		// Keyboard focus on a file row, and on the phone's file picker.
		if (want("changes-focus")) {
			await changes("kinds");
			await page.keyboard.press("Tab");
			await page.locator("[data-file]").nth(1).focus();
			await shot(page, v, "changes-focus");
		}
		if (!v.name.startsWith("desktop") && want("diff-focus")) {
			await changes("kinds");
			await file("assets/logo.png");
			await page.keyboard.press("Tab");
			await page.locator(".ch-sw-mid").focus();
			await shot(page, v, "diff-focus");
		}
		if (want("changes-many-folded")) {
			await changes("many");
			const folds = page.locator(".ch-fold");
			for (let i = (await folds.count()) - 1; i > 0; i--) await folds.nth(i).click();
			await page.evaluate(() => window.scrollTo(0, 0));
			await shot(page, v, "changes-many-folded", true);
		}
		if (want("changes-kinds", "diff-conflict", "diff-binary", "diff-renamed", "diff-deleted", "diff-cut", "diff-cut-end", "diff-error", "diff-scroll")) {
			await changes("kinds");
			await shot(page, v, "changes-kinds", true);
			await file("src/billing/invoice.rs");
			await shot(page, v, "diff-conflict");
			await page.getByRole("button", { name: "Wrap long lines" }).click();
			await shot(page, v, "diff-scroll");
			await page.getByRole("button", { name: "Wrap long lines" }).click();
			await page.locator(".page-back").click();
			await file("assets/logo.png");
			await shot(page, v, "diff-binary");
			await page.locator(".page-back").click();
			await file("src/billing/amount.rs");
			await shot(page, v, "diff-renamed");
			await page.locator(".page-back").click();
			await file("src/legacy/float_amounts.rs");
			await shot(page, v, "diff-deleted");
			await page.locator(".page-back").click();
			await file("migrations/0004_backfill.sql");
			await shot(page, v, "diff-cut");
			for (let i = 0; i < 12 && (await page.locator(".ch-more-rows").count()); i++) {
				await page.locator(".ch-more-rows").scrollIntoViewIfNeeded();
				await page.waitForTimeout(150);
			}
			await page.locator(".ch-cut").scrollIntoViewIfNeeded();
			await shot(page, v, "diff-cut-end");
			await page.locator(".page-back").click();
			await file("src/checkout/total.tsx");
			await shot(page, v, "diff-error");
		}

		/** The api-server sandbox's settings, from its agent screen. */
		const settings = async (scenario) => {
			await go(scenario);
			await page.locator(`[data-agent="a1b2c3d4:0"]`).first().click();
			await page.getByRole("button", { name: "More" }).click();
			await page.getByRole("menuitem", { name: "Sandbox settings" }).click();
			await page.getByRole("heading", { name: "Network" }).waitFor();
		};
		const showSection = (name) => page.getByRole("heading", { name }).evaluate((e) => {
			e.scrollIntoView({ block: "start" });
			window.scrollBy(0, -88);
		});
		await settings("agents");
		await shot(page, v, "settings", true);
		if (!only || only.includes("toast")) {
			await page.getByLabel("Host").fill("example.com");
			await page.getByRole("button", { name: "Block" }).click();
			await page.locator(".toast").waitFor();
			await page.waitForTimeout(200);
			await page.screenshot({ path: `${out}/${v.name}-toast.png` });
			console.log(`ok ${v.name} toast`);
		}
		// Rules, a mount and two projects; then the first press of a Remove, waiting for the second.
		if (want("settings-rules", "settings-confirm")) {
			await settings("agents&sandbox=rules");
			await shot(page, v, "settings-rules", true);
			await page.getByRole("button", { name: "Remove billing-migrations-for-the-2027-pricing-tiers" }).click();
			await shot(page, v, "settings-confirm");
		}
		// Mid-restart, scrolled down: the restart strip stays under the bar.
		if (want("settings-restarting")) {
			await settings("agents&sandbox=restarting");
			await showSection("Credentials");
			await shot(page, v, "settings-restarting");
		}
		if (want("settings-failed")) {
			await settings("agents&sandbox=failed");
			await shot(page, v, "settings-failed");
		}
		// The machine refuses the change: the error shows in the section that sent it.
		if (want("settings-refused")) {
			await settings("agents&sandbox=refused");
			await page.getByLabel("Host").fill("registry.npmjs.org");
			await page.getByRole("button", { name: "Allow" }).click();
			await page.locator(".section-error").waitFor();
			await showSection("Network");
			await shot(page, v, "settings-refused");
		}

		await go("agents");
		await page.getByRole("button", { name: "Profile" }).click();
		await page.getByRole("heading", { name: "Devices" }).waitFor();
		await shot(page, v, "profile", true);
		await settings(page, "agent-defaults");
		await page.getByRole("button", { name: "Edit Claude Code instructions" }).waitFor();
		await shot(page, v, "profile-files", true);
		// A control near the top: its toast shows at the bottom.
		if (want("toast-profile")) {
			await page.getByRole("heading", { name: "Learned memory" }).evaluate((e) => {
				e.scrollIntoView({ block: "start" });
				window.scrollBy(0, -88);
			});
			await page.getByLabel("Learn memory from agents").click();
			await page.locator(".toast").waitFor();
			await page.waitForTimeout(300);
			await shot(page, v, "toast-profile");
			await page.locator(".toast").waitFor({ state: "detached" });
			await page.evaluate(() => window.scrollTo(0, 0));
		}
		await page.getByRole("button", { name: "Edit Claude Code instructions" }).click();
		await shot(page, v, "profile-editor");
		// Unsaved text: the first Back asks.
		if (want("profile-editor-unsaved")) {
			await page.getByLabel("Contents of CLAUDE.md").fill("# How we work\n\n- Write the failing test first.\n- Keep commits small.\n- Ask before a migration.\n");
			await page.locator(".page-back").click();
			await shot(page, v, "profile-editor-unsaved");
		}
		const profileOf = async (scenario, ready) => {
			await go(scenario);
			await settings(page, "agent-defaults");
			await page.locator(ready).first().waitFor();
		};
		if (want("profile-full", "profile-confirm")) {
			await profileOf("agents&profile=full", ".memory-btn");
			await page.locator(".memory-btn").first().click();
			await page.evaluate(() => window.scrollTo(0, 0));
			await shot(page, v, "profile-full", true);
			await page.getByRole("button", { name: "Remove the review skill for Claude Code" }).click();
			await showSection("Skills");
			await shot(page, v, "profile-confirm");
		}
		if (want("profile-loading")) {
			await profileOf("agents&profile=loading", ".profile-loading");
			await shot(page, v, "profile-loading");
		}
		if (want("profile-error")) {
			await profileOf("agents&profile=error", ".load-failed");
			await shot(page, v, "profile-error");
		}
		if (want("profile-offline")) {
			await profileOf("agents&fleet=down", ".settings-note");
			await shot(page, v, "profile-offline");
		}

		// The theme: each forced choice against this variant's system preference.
		const tab = async (label) => {
			for (let i = 0; i < 40; i++) {
				await page.keyboard.press("Tab");
				if (await page.evaluate((l) => (document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.closest("label")?.textContent ?? "").startsWith(l), label)) return;
			}
			throw new Error(`no ${label} in the tab order`);
		};
		for (const t of ["light", "dark"]) {
			if (!want(`theme-${t}-agents`, `theme-${t}-terminal`, `theme-${t}-profile`)) continue;
			await go("agents");
			await page.evaluate((x) => localStorage.setItem("dine.theme", x), t);
			await go("agents");
			const seen = await page.evaluate(() => [document.documentElement.dataset.theme, ...[...document.querySelectorAll('meta[name="theme-color"]')].map((m) => m.content)]);
			const bar = t === "dark" ? "#0d1013" : "#f6f7f5";
			if (JSON.stringify(seen) !== JSON.stringify([t, bar, bar])) failures.push(`${v.name} theme-${t}: html and status bar show ${seen.join(" ")}`);
			await page.locator("[data-agent]").first().waitFor();
			await shot(page, v, `theme-${t}-agents`);
			await page.locator("[data-agent]").first().click();
			await page.locator(".xterm").waitFor();
			await shot(page, v, `theme-${t}-terminal`);
			await go("agents");
			await profile(page);
			await page.getByRole("heading", { name: "Preferences" }).waitFor();
			await shot(page, v, `theme-${t}-profile`);
		}
		if (want("theme-header-focus", "theme-header-pressed", "theme-toast", "theme-picker-focus")) {
			await go("agents");
			await page.evaluate(() => localStorage.removeItem("dine.theme"));
			await go("agents");
			await page.locator("[data-agent]").first().waitFor();
			await tab("Theme:");
			await shot(page, v, "theme-header-focus");
			const b = await page.getByRole("button", { name: /^Theme:/ }).boundingBox();
			await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
			await page.mouse.down();
			await shot(page, v, "theme-header-pressed");
			await page.mouse.up();
			await page.locator(".toast").waitFor();
			await page.waitForTimeout(300);
			await shot(page, v, "theme-toast");
			await page.locator(".toast").waitFor({ state: "detached" });
			await profile(page);
			await page.getByRole("heading", { name: "Preferences" }).waitFor();
			await tab("Light");
			await page.keyboard.press("ArrowRight");
			await shot(page, v, "theme-picker-focus");
			await page.evaluate(() => localStorage.removeItem("dine.theme"));
		}
	} catch (e) {
		failures.push(`${v.name}: ${String(e).split("\n")[0]}`);
		console.log(`FAIL ${v.name}: ${String(e).split("\n")[0]}`);
		await page.screenshot({ path: `${out}/${v.name}-failure.png` }).catch(() => {});
	}
	await browser.close();
}
if (failures.length) {
	console.log(`${failures.length} failures`);
	process.exit(1);
}
