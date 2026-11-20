// The Search palette end to end, on the demo data (?demo=agents): opened from
// several pages and every entry point, it finds each kind of place, Enter
// opens the best place to go, and stop or delete is never the default.
// Usage: node search.mjs <base-url>   (scripts/e2e-search.sh serves web/dist)
import { chromium, devices } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});

async function page(device = { viewport: { width: 1280, height: 860 } }) {
	const ctx = await browser.newContext({ ...device });
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	return p;
}

const field = (p) => p.getByRole("combobox", { name: /^Search/ });
const path = (p) => new URL(p.url()).pathname;

/** The listed results, in order: key, label, whether chosen, whether it stops or deletes. */
const results = (p) =>
	p.locator("#pal-list [role=option]").evaluateAll((els) =>
		els.map((e) => ({ key: e.dataset.key ?? "", agent: /\btone-/.test(e.className), label: e.querySelector(".pal-label")?.textContent ?? "", on: e.getAttribute("aria-selected") === "true", danger: e.classList.contains("danger") })),
	);

async function openFromSidebar(p) {
	await p.locator(".side .quick").click();
	await field(p).waitFor();
}

async function type(p, q) {
	await field(p).fill(q);
	await p.waitForTimeout(50);
	return results(p);
}

/** Typing `q` chooses a result whose key starts with `want`, and Enter goes to an address matching `to`. */
async function opens(p, q, want, to) {
	await openFromSidebar(p);
	await type(p, q);
	// Workflows, schedules and GitHub arrive a moment after a load; the open palette shows them when they do.
	let on;
	for (const t0 = Date.now(); Date.now() - t0 < 5000; await p.waitForTimeout(100)) {
		on = (await results(p)).find((r) => r.on);
		if (on?.key.startsWith(want)) break;
	}
	check(!!on && on.key.startsWith(want), `"${q}" chooses ${want}..., chose ${on?.key ?? "nothing"}`);
	await field(p).press("Enter");
	await p.waitForURL((u) => to.test(u.pathname), { timeout: 5000 }).catch(() => {});
	check(to.test(path(p)), `"${q}" + Enter opens ${to}, at ${path(p)}`);
	check((await p.locator(".palette").count()) === 0 || (await p.locator(".palette-wrap.closing").count()) === 1, `"${q}" + Enter closes the palette`);
}

// Every kind of place is found from the All agents page, and Enter opens it.
{
	const p = await page();
	await openFromSidebar(p);
	check(await field(p).evaluate((e) => e === document.activeElement), "the sidebar Search focuses the search box");
	const rest = await results(p);
	check(rest.length > 0 && rest.every((r) => !r.danger), "with nothing typed, no stop or delete is listed");
	const agent = rest.find((r) => r.agent);
	await field(p).press("Escape");
	await p.locator(".palette").waitFor({ state: "detached" });
	check(true, "Esc closes the palette");

	// Two words of its title: a whole sentence is an instruction, and proposes (command-bar.mjs).
	await opens(p, agent.label.split(" ").slice(0, 2).join(" "), "agent:", /^\/a\//);
	await p.goto(`${base}/?demo=agents`);
	await opens(p, "inbox", "workflow:", /^\/workflows\/./);
	await opens(p, "studio", "host:", /^\/h\//);
	await opens(p, "cloud-vm", "host:", /^\/h\//);
	await opens(p, "morning", "schedule:", /^\/schedules\/./);
	await opens(p, "credentials", "settings:credentials", /^\/settings\/credentials/);
	await opens(p, "connectors", "settings:connectors", /^\/settings\/connectors/);
	await opens(p, "payments", "repo:", /^\/r\/payments/);
	await opens(p, "your prs", "gh:", /^\/github\/prs/);
	await opens(p, "new agent", "new", /^\/new/);
	await p.context().close();
}

// Stops and deletes: listed after every place to go, never chosen until the person moves to one.
{
	const p = await page();
	await openFromSidebar(p);
	const all = await type(p, "stop");
	const stops = all.filter((r) => r.danger);
	check(stops.length > 0, `"stop" lists stop actions (${stops.length})`);
	check(!all.some((r) => r.on && r.danger), `"stop" chooses no stop by default`);
	// An agent's own words list it before its stop.
	const victim = stops[0].label.replace(/^Stop /, "");
	const list = await type(p, victim);
	const firstDanger = list.findIndex((r) => r.danger);
	check(list[0] && !list[0].danger && list[0].on, `"${victim}": the first result goes somewhere and is chosen`);
	check(firstDanger === -1 || list.slice(firstDanger).every((r) => r.danger), `"${victim}": stops and deletes come last`);
	// The arrows walk the results in the order they show.
	await field(p).press("ArrowDown");
	const moved = await results(p);
	check(moved.findIndex((r) => r.on) === 1, "ArrowDown chooses the next listed result");
	await field(p).press("ArrowUp");
	check((await results(p)).findIndex((r) => r.on) === 0, "ArrowUp goes back");
	// Only stops match: Enter does nothing.
	await type(p, "stop");
	const before = path(p);
	await field(p).press("Enter");
	check(path(p) === before && (await p.locator(".palette").count()) === 1, "Enter with only stops listed stops nothing and stays open");
	await p.context().close();
}

// Ctrl K and Cmd K from other pages, and typing goes into the search box.
{
	const p = await page();
	for (const [where, go] of [
		["the agent list", async () => {}],
		["a workflow", () => p.locator(".side").getByRole("link", { name: "Inbox triage" }).click()],
		["Settings", () => p.locator(".side").getByRole("button", { name: "Settings" }).click()],
		["the schedules", () => p.locator(".side").getByRole("button", { name: "All schedules" }).click()],
	]) {
		await go();
		await p.waitForTimeout(300);
		for (const key of ["Control+k", "Meta+k"]) {
			await p.keyboard.press(key);
			const open = await field(p).isVisible().catch(() => false);
			check(open, `${key} opens Search on ${where}`);
			if (!open) continue;
			await p.keyboard.type("stud");
			check((await field(p).inputValue()) === "stud", `${key} on ${where}: typing goes into the search box`);
			await p.keyboard.press("Escape");
			await p.locator(".palette").waitFor({ state: "detached" });
		}
	}
	// An agent's page with its terminal focused.
	await p.locator(".brand-home").click();
	await p.locator("main [data-agent]").first().click();
	await p.waitForURL((u) => u.pathname.startsWith("/a/"));
	const term = p.locator(".xterm");
	if (await term.waitFor({ timeout: 10_000 }).then(() => true, () => false)) {
		await term.click();
		check(await p.evaluate(() => !!document.activeElement?.closest(".term-screen, .xterm")), "the terminal has the focus");
		await p.keyboard.press("Meta+k");
		check(await field(p).isVisible().catch(() => false), "Meta+K from a focused terminal opens Search");
		if (await field(p).isVisible().catch(() => false)) {
			await p.keyboard.type("hetz");
			check((await field(p).inputValue()) === "hetz", "with the terminal focused, typing after Meta+K goes into the search box");
			await p.keyboard.press("Escape");
			await p.locator(".palette").waitFor({ state: "detached" });
		}
		// Ctrl K in a terminal is the program's (a shell's kill-line), as Ctrl B is.
		await term.click();
		await p.keyboard.press("Control+k");
		await p.waitForTimeout(200);
		check((await p.locator(".palette").count()) === 0, "Ctrl+K in a focused terminal reaches the program, not Search");
	} else check(false, "the agent page shows a terminal");
	await p.context().close();
}

// Phones: the top bar's Search, and the menu's.
{
	const phone = { ...devices["iPhone 15"], defaultBrowserType: undefined };
	delete phone.defaultBrowserType;
	const p = await page(phone);
	await p.locator(".top").getByRole("button", { name: "Search" }).click();
	check(await field(p).isVisible(), "phone: the top bar's Search opens the palette");
	let list = await type(p, "inbox");
	// Workflows arrive a moment after a load, as in opens().
	for (const t0 = Date.now(); !list.find((r) => r.on)?.key.startsWith("workflow:") && Date.now() - t0 < 5000; list = await results(p)) await p.waitForTimeout(100);
	check(list.find((r) => r.on)?.key.startsWith("workflow:"), "phone: a workflow is found");
	await field(p).press("Enter");
	await p.waitForURL((u) => u.pathname.startsWith("/workflows/"), { timeout: 5000 }).catch(() => {});
	check(path(p).startsWith("/workflows/"), `phone: Enter opens the workflow, at ${path(p)}`);
	await p.getByRole("button", { name: "Open menu" }).click();
	await p.locator(".side .quick").click();
	check(await field(p).isVisible(), "phone: the menu's Search opens the palette");
	await p.context().close();
}

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
