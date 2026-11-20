// Every screen and every overlay clears a notched iPhone's status bar and home bar: the iOS app (and a Home Screen web
// app) lays the page edge to edge (viewport-fit=cover), so a surface that ignores env(safe-area-inset-*) draws under
// the clock or the home indicator. On the demo data (?demo=agents) at 390 x 844 with an iPhone 12's insets (47 px top,
// 34 px bottom; Chromium has none, so the page's --safe-* tokens are set to them), for each route and overlay:
// nothing a person reads or presses starts above the status bar at the top of the page, and nothing on a surface that
// stays put (fixed or sticky: bars, drawers, sheets, menus, dialogs, toasts) ends inside the home bar.
// Usage: node safe-area.mjs <base-url> [screenshot-dir]   (scripts/e2e-safe-area.sh serves web/dist)
import { chromium } from "playwright";

const [base, shots] = process.argv.slice(2);
const TOP = 47;
const BOTTOM = 34;
const W = 390;
const H = 844;
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: "dark" });
const p = await ctx.newPage();
p.on("pageerror", (e) => check(false, `page error: ${e.message}`));

const go = (view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const settle = () => p.waitForTimeout(700);
const insets = () => p.addStyleTag({ content: `:root, :root[style] { --safe-t: ${TOP}px !important; --safe-b: ${BOTTOM}px !important; --safe-l: 0px !important; --safe-r: 0px !important; }` });
const home = async () => {
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await insets();
	await settle();
};

/** What a person reads or presses that sits in the status bar, or on a surface that stays put and reaches into the home bar. */
const faults = () =>
	p.evaluate(
		([top, bottom, w, h]) => {
			const out = [];
			const sel = "button, a[href], input, select, textarea, [role=menuitem], [role=menuitemcheckbox], [role=tab], [role=option], h1, h2, .logo, .brand, .kind-tile, .bell-panel, .toast";
			const stays = (el) => {
				for (let e = el; e && e !== document.documentElement; e = e.parentElement) {
					const pos = getComputedStyle(e).position;
					if (pos === "fixed" || pos === "sticky") return true;
				}
				return false;
			};
			const shown = (el) => {
				for (let e = el; e; e = e.parentElement) {
					const s = getComputedStyle(e);
					if (s.visibility === "hidden" || s.display === "none" || Number(s.opacity) === 0 || e.inert || e.getAttribute("aria-hidden") === "true") return false;
				}
				return true;
			};
			for (const el of document.querySelectorAll(sel)) {
				const r = el.getBoundingClientRect();
				if (r.width < 2 || r.height < 2) continue;
				// Off screen (a closed drawer slid away, a page scrolled past): not drawn where the bars are.
				if (r.right <= 0 || r.left >= w || r.bottom <= 0 || r.top >= h) continue;
				if (!shown(el)) continue;
				// Covered by something else at its centre (a scrim, an open sheet): not reachable there anyway.
				const cx = Math.min(w - 1, Math.max(0, r.left + r.width / 2));
				const cy = Math.min(h - 1, Math.max(0, r.top + r.height / 2));
				const hit = document.elementFromPoint(cx, cy);
				if (hit && !el.contains(hit) && !hit.contains(el)) continue;
				const name = (el.getAttribute("aria-label") || el.textContent || el.className || el.tagName).toString().trim().replace(/\s+/g, " ").slice(0, 40);
				if (r.top < top - 0.5) out.push(`${name} starts at ${Math.round(r.top)} (status bar is ${top})`);
				else if (stays(el) && r.bottom > h - bottom + 0.5) out.push(`${name} ends at ${Math.round(r.bottom)} (home bar from ${h - bottom})`);
			}
			return out;
		},
		[TOP, BOTTOM, W, H],
	);

const at = async (name, setup) => {
	try {
		await setup();
		await settle();
		const f = await faults();
		check(f.length === 0, `${name}: clear of the status bar and the home bar${f.length ? `: ${f.join("; ")}` : ""}`);
		if (shots) await p.screenshot({ path: `${shots}/safe-${name.replace(/\W+/g, "-")}.png` });
	} catch (e) {
		check(false, `${name}: could not open (${String(e.message ?? e).split("\n")[0]})`);
	}
};

const agent = { name: "agent", machine: "m-workstation", agent: "c9d0e1f2:0" };
const more = () => p.locator(".page-bar [aria-label^='More']").click();

await home();
await at("agents list", async () => {});
// Notifications are switched on in Settings > Notifications only: no standing prompt on the list or the profile.
check((await p.getByText(/Notify me when an agent needs input/).count()) === 0, "agents list: no notifications prompt");
await go({ name: "profile" });
await settle();
check((await p.getByText(/Notify me when an agent needs input/).count()) === 0, "profile: no notifications prompt");
await go({ name: "config", section: "notifications" });
await settle();
check(await p.getByRole("button", { name: "Show push notifications here" }).isVisible(), "Settings > Notifications still switches push on for this device");
await home();
await at("sidebar drawer", () => p.locator(".page-bar .page-menu").first().click());
await home();
await at("search", () => p.locator(".page-bar .bar-search").first().click());
await home();
for (const [name, view] of [
	["new agent", { name: "new" }],
	["new schedule", { name: "schedule-new" }],
	["new workflow", { name: "workflow-new" }],
	["workflows", { name: "workflows" }],
	["schedules", { name: "schedules" }],
	["artifacts", { name: "artifacts" }],
	["hosts", { name: "hosts" }],
	["network", { name: "network" }],
	["github", { name: "github", list: "needs" }],
	["profile", { name: "profile" }],
	["settings", { name: "config", section: "appearance" }],
]) {
	await at(name, () => go(view));
}
await at("settings menu", async () => {
	await go({ name: "config", section: "appearance" });
	await settle();
	await p.locator(".page-bar .page-menu").first().click();
});
await home();
await at("agent", () => go(agent));
await at("agent menu", more);
await at("notifications", () => p.getByRole("menuitem", { name: /^Notifications/ }).click());
await home();
await go(agent);
await settle();
await at("agent warnings", async () => {
	await more();
	await p.getByRole("menuitem", { name: /^Out of memory/ }).click();
});
await home();
await go(agent);
await settle();
await at("ports sheet", async () => {
	await more();
	await p.getByRole("menuitem", { name: /^Ports/ }).click();
});
await home();
await go(agent);
await settle();
await at("cpu and memory", async () => {
	await more();
	await p.getByRole("menuitem", { name: /^CPU and memory/ }).click();
});
await home();
await go(agent);
await settle();
await at("resize sheet", async () => {
	await more();
	await p.getByRole("menuitem", { name: /^Resize/ }).click();
});
await home();
await go(agent);
await settle();
await at("select text and toast", async () => {
	await more();
	await p.getByRole("menuitem", { name: /^Select and copy text/ }).click();
	await settle();
	await p.getByRole("button", { name: "Copy", exact: true }).first().click();
});
await home();
await go(agent);
await settle();
await at("agent typing", () => p.locator(".term-host textarea").focus());
await at("agent actions", async () => {
	await p.evaluate(() => document.activeElement?.blur());
	await p.locator('.action-pill [aria-label="Add files and more"]').click();
});

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
