// Form alignment checks and screenshots, from the demo data (?demo=agents),
// on a phone, a tablet and a desktop width, light and dark. In every list of rows
// with controls: switches share one x, the last button of each row shares
// one right edge, selects form one column of one width, a row's buttons are equally wide and its mark, switch and
// buttons sit on one vertical centre. Button groups have one height and
// width. Credentials and Connectors end their row buttons at one x. No page
// scrolls sideways.
// Usage: node form-layout.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { settings } from "./settings-nav.mjs";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const variants = [
	{ name: "phone-light", viewport: { width: 390, height: 844 }, scheme: "light", phone: true },
	{ name: "phone-dark", viewport: { width: 390, height: 844 }, scheme: "dark", phone: true },
	{ name: "tablet-light", viewport: { width: 900, height: 1000 }, scheme: "light" },
	{ name: "desktop-light", viewport: { width: 1280, height: 860 }, scheme: "light" },
	{ name: "desktop-dark", viewport: { width: 1280, height: 860 }, scheme: "dark" },
];
const screens = [
	{ name: "credentials", open: (p) => settings(p, "credentials"), sameEdge: true },
	{ name: "connectors", open: (p) => settings(p, "connectors"), expand: true, sameEdge: true },
	{ name: "new-agent", open: (p) => p.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "new" }, replace: false } }))), expand: true },
	{ name: "agent-defaults", open: (p) => settings(p, "agent-defaults"), sameEdge: true },
	{ name: "notifications", open: (p) => settings(p, "notifications") },
	{ name: "sandboxes", open: (p) => settings(p, "sandboxes") },
	{ name: "machines", open: (p) => settings(p, "machines"), expand: true, sameEdge: true },
	{ name: "users", open: (p) => settings(p, "users"), sameEdge: true },
	{ name: "appearance", open: (p) => settings(p, "appearance") },
	{ name: "sandbox-settings", open: async (p) => (await settings(p, "sandboxes"), await p.locator(".content a.file-btn").first().click()), expand: true },
	{ name: "workflow-edit", open: (p) => p.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "workflow-edit", id: "inbox-triage" }, replace: false } }))), expand: true },
];
const only = process.env.ONLY ? process.env.ONLY.split(",") : null;

/** Every misalignment on the page, as sentences. */
function misaligned(phone) {
	const px = (n) => Math.round(n);
	const box = (e) => e.getBoundingClientRect();
	const mid = (r) => r.top + r.height / 2;
	const seen = (e) => {
		const r = box(e);
		return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden";
	};
	const text = (e) => e.textContent.trim().replace(/\s+/g, " ").slice(0, 40);
	const bad = [];
	const root = document.documentElement;
	if (root.scrollWidth > innerWidth + 1) bad.push(`the page scrolls sideways by ${root.scrollWidth - innerWidth}px`);
	for (const list of document.querySelectorAll(".content ul")) {
		const rows = [...list.children].filter((li) => li.tagName === "LI" && seen(li) && li.querySelector("button, input.switch, [role=combobox]"));
		if (rows.length < 2) continue;
		const facts = rows.map((li) => {
			// Controls of the row itself, not of a form or details inside it.
			const own = (sel) => [...li.querySelectorAll(sel)].filter((e) => seen(e) && e.closest("li") === li && !li.contains(e.closest(".srow-main, .row-main, form, .panel")));
			const buttons = own("button.btn, a.btn");
			const sw = own("input.switch")[0];
			const mark = own(".cred-icon, .cred-face, .row-icon")[0];
			return { li, buttons, sw, mark };
		});
		const switches = facts.filter((f) => f.sw);
		if (switches.length > 1) {
			const xs = switches.map((f) => px(box(f.sw).left));
			if (Math.max(...xs) - Math.min(...xs) > 1) bad.push(`switches at different x (${[...new Set(xs)].join(", ")}) in "${text(list)}"`);
		}
		// Selects down one column: one left edge, one width.
		const picks = rows.flatMap((li) => [...li.querySelectorAll("[role=combobox], select")].filter((e) => seen(e) && e.closest("li") === li).slice(-1));
		if (picks.length > 1) {
			const ls = picks.map((e) => px(box(e).left));
			const ws = picks.map((e) => px(box(e).width));
			if (Math.max(...ls) - Math.min(...ls) > 1 || Math.max(...ws) - Math.min(...ws) > 1) bad.push(`selects not in one column (x ${ls.join(", ")}; widths ${ws.join(", ")}) in "${text(list)}"`);
		}
		const withButtons = facts.filter((f) => f.buttons.length);
		const rights = withButtons.map((f) => px(box(f.buttons[f.buttons.length - 1]).right));
		if (rights.length > 1 && Math.max(...rights) - Math.min(...rights) > 1) bad.push(`last buttons end at different x (${[...new Set(rights)].join(", ")}) in "${text(list)}"`);
		for (const f of facts) {
			const ws = f.buttons.map((b) => px(box(b).width));
			if (ws.length > 1 && Math.max(...ws) - Math.min(...ws) > 1) bad.push(`buttons of unequal width (${ws.join(", ")}) in row "${text(f.li)}"`);
			const pick = [...f.li.querySelectorAll("[role=combobox], select")].filter((e) => seen(e) && e.closest("li") === f.li).at(-1);
			// Narrow rows put their controls on a line of their own: nothing to centre against.
			if (phone || (f.mark && [...f.buttons, pick].some((b) => b && box(b).top >= box(f.mark).bottom))) continue;
			const centres = [f.mark, f.sw, pick, ...f.buttons].filter(Boolean).map((e) => mid(box(e)));
			if (centres.length > 1 && Math.max(...centres) - Math.min(...centres) > 2) bad.push(`mark, switch and buttons not on one centre line in row "${text(f.li)}"`);
		}
	}
	for (const g of document.querySelectorAll(".content [role=group]:has(> .btn), .content .btn-group, .content .add-accounts")) {
		const bs = [...g.querySelectorAll(".btn")].filter(seen);
		if (bs.length < 2) continue;
		const hs = bs.map((b) => px(box(b).height));
		const ws = bs.map((b) => px(box(b).width));
		if (Math.max(...hs) - Math.min(...hs) > 1) bad.push(`buttons of different heights (${hs.join(", ")}) in group "${text(g)}"`);
		if (Math.max(...ws) - Math.min(...ws) > 1) bad.push(`buttons of different widths (${ws.join(", ")}) in group "${text(g)}"`);
	}
	// Cards' chevrons in one column, whether or not a card shows a state.
	const chevrons = [...document.querySelectorAll(".content .scard-list > .scard > .scard-heading .scard-chevron")].filter(seen).map((e) => px(box(e).right));
	if (chevrons.length > 1 && Math.max(...chevrons) - Math.min(...chevrons) > 1) bad.push(`card chevrons at different x (${[...new Set(chevrons)].join(", ")})`);
	// A name squeezed to a sliver by the controls beside it.
	for (const t of document.querySelectorAll(".content .srow-main, .content .scard-text, .content .access-text"))
		if (seen(t) && box(t).width < 96) bad.push(`text squeezed to ${px(box(t).width)}px: "${text(t)}"`);
	const ends = [...document.querySelectorAll(".content li")].flatMap((li) => {
		const bs = [...li.querySelectorAll("button.btn")].filter((b) => seen(b) && b.closest("li") === li && !li.contains(b.closest(".srow-main, .row-main, form, .panel")));
		return bs.length ? [px(box(bs[bs.length - 1]).right)] : [];
	});
	return { bad, end: ends.length ? Math.max(...ends) : null };
}

const failures = [];
const browser = await chromium.launch(launch);
for (const v of variants) {
	const ctx = await browser.newContext({ viewport: v.viewport, colorScheme: v.scheme, serviceWorkers: "block", hasTouch: !!v.phone, isMobile: !!v.phone });
	const page = await ctx.newPage();
	page.on("pageerror", (e) => failures.push(`${v.name}: page error: ${e.message}`));
	await page.goto(`${base}/?demo=agents`);
	await page.locator("[data-agent]").first().waitFor({ timeout: 30_000 });
	let edge = null;
	for (const s of screens) {
		if (only && !only.includes(s.name)) continue;
		await s.open(page);
		await page.locator(".content :is(h1, .field)").first().waitFor();
		await page.waitForLoadState("networkidle");
		await page.waitForTimeout(500);
		// Open every folded section, nested ones too, as each opening reveals more.
		const folded = page.locator(".content [aria-expanded=false]:visible:not([role=combobox], [aria-haspopup])");
		for (let i = 0; s.expand && i < 20 && (await folded.count()); i++) await folded.first().click({ timeout: 2000 });
		await page.waitForTimeout(500);
		const { bad, end } = await page.evaluate(misaligned, !!v.phone);
		// Rows on different pages end their buttons at the same x.
		if (end !== null && s.sameEdge) {
			if (edge === null) edge = end;
			else if (Math.abs(edge - end) > 1) bad.push(`row buttons end at x ${end}, not at ${edge} as on the pages before`);
		}
		for (const b of bad) failures.push(`${v.name} ${s.name}: ${b}`);
		console.log(`${bad.length ? "FAIL" : "ok  "} ${v.name} ${s.name}${bad.length ? `\n  ${bad.join("\n  ")}` : ""}`);
		if (out) await page.screenshot({ path: `${out}/${v.name}-${s.name}.png`, fullPage: true });
	}
	await ctx.close();
}
await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} misalignments`);
	process.exit(1);
}
