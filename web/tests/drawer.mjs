// On a phone, every overlay closes when the page changes, as in every mobile app: the sidebar drawer when one of its
// items is tapped, when Back is pressed and when anything else moves the app to another page; More's menu and the
// notifications panel too. The drawer also closes on a tap on the dimmed backdrop and on a swipe to the left. On the
// demo data (?demo=agents) at 390 x 844.
// Usage: node drawer.mjs <base-url>   (scripts/e2e-drawer.sh serves web/dist)
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: "dark" });
const p = await ctx.newPage();
p.on("pageerror", (e) => check(false, `page error: ${e.message}`));
const go = (view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const settle = () => p.waitForTimeout(400);
const drawerOpen = () => p.locator(".side.open").count().then((n) => n > 0);
const openDrawer = async () => {
	await p.locator(".page-bar .page-menu").first().click();
	await settle();
	return drawerOpen();
};

await p.goto(`${base}/?demo=agents`);
await p.locator(".app").waitFor();
await settle();

check(await openDrawer(), "the menu button opens the drawer");
await p.locator(".side.open .side-item", { hasText: "Workflows" }).first().click();
await settle();
check(!(await drawerOpen()), "tapping an item in the drawer opens its page and closes the drawer");

// From one page to another of the same kind (no list filter between them).
check(await openDrawer(), "the drawer opens again on Workflows");
await p.locator(".side.open .side-item", { hasText: "Artifacts" }).first().click();
await settle();
check(!(await drawerOpen()), "from Workflows, tapping Artifacts closes the drawer");

check(await openDrawer(), "the drawer opens on Artifacts");
await go({ name: "schedules" });
await settle();
check(!(await drawerOpen()), "a page change from anywhere else closes the drawer");

check(await openDrawer(), "the drawer opens on Schedules");
await p.evaluate(() => history.back());
await settle();
check(!(await drawerOpen()), "Back closes the drawer");

check(await openDrawer(), "the drawer opens for the backdrop");
await p.locator(".nav-backdrop").click({ position: { x: 370, y: 400 } });
await settle();
check(!(await drawerOpen()), "a tap on the dimmed backdrop closes the drawer");

check(await openDrawer(), "the drawer opens for a swipe");
{
	const cdp = await ctx.newCDPSession(p);
	const touch = (type, x) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y: 400, id: 1 }] });
	await touch("touchStart", 240);
	for (const x of [210, 170, 130, 90]) await touch("touchMove", x);
	await touch("touchEnd", 90);
}
await settle();
check(!(await drawerOpen()), "a swipe to the left closes the drawer");

// The agent's More menu and the notifications panel close when the page changes too.
await go({ name: "agent", machine: "m-workstation", agent: "a1b2c3d4:0" });
await p.locator(".term-host .xterm-rows").waitFor();
await p.locator(".page-bar [aria-label^='More']").click();
await p.getByRole("menu").first().waitFor();
await go({ name: "agent", machine: "m-workstation", agent: "c9d0e1f2:0" });
await settle();
check((await p.locator(".menu-wrap").count()) === 0, "More's menu closes when another agent opens");

await go({ name: "list" });
await settle();
await p.locator(".page-bar .bell-btn").first().click();
await p.locator(".bell-panel").waitFor();
await go({ name: "workflows" });
await settle();
check(!(await p.locator(".bell-panel").isVisible()), "the notifications panel closes when the page changes");

// In every design direction and both themes, the open drawer is a solid sheet: its ground is opaque and nothing of the
// page under it shows through. Hiding the page must leave the drawer's pixels exactly as they were.
for (const look of [1, 2, 3, 4])
	for (const scheme of ["light", "dark"]) {
		const c = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true, colorScheme: scheme });
		await c.addInitScript((t) => localStorage.setItem("dine.theme", t), scheme);
		const q = await c.newPage();
		await q.goto(`${base}/?demo=agents&look=${look}`);
		await q.locator(".app").waitFor();
		await q.waitForTimeout(600);
		await q.locator(".page-bar .page-menu, .top .menu-btn").filter({ visible: true }).first().click();
		await q.waitForTimeout(600);
		const box = await q.locator(".side.open").boundingBox();
		const alpha = await q.locator(".side.open").evaluate((e) => {
			const m = getComputedStyle(e).backgroundColor.match(/[\d.]+/g) ?? [];
			const img = getComputedStyle(e).backgroundImage;
			return img !== "none" ? 1 : m.length === 4 ? Number(m[3]) : m.length === 3 ? 1 : 0;
		});
		check(alpha === 1, `look ${look}, ${scheme}: the open drawer's ground is opaque (alpha ${alpha})`);
		const clip = { x: box.x, y: box.y, width: Math.min(box.width, 390 - box.x), height: Math.min(box.height, 844 - box.y) };
		const before = await q.screenshot({ clip, animations: "disabled" });
		await q.addStyleTag({ content: ".shell-body .page { visibility: hidden !important }" });
		await q.waitForTimeout(100);
		const after = await q.screenshot({ clip, animations: "disabled" });
		check(before.equals(after), `look ${look}, ${scheme}: nothing of the page shows through the open drawer`);
		await c.close();
	}

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
