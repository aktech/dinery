// The sidebar's hierarchy on the demo data (?demo=agents), on a desktop and
// in the phone drawer, light and dark: a section heading is full ink, a size
// over its items, its icon in the top-level icon column and its caret at the
// right edge; its items start where the heading's text does, in muted ink,
// hanging off a thin tree line, close together, with clear space between groups;
// a child row's icon sits where its parent's label starts.
// Usage: node sidebar.mjs <base-url> [screenshot-dir]   (scripts/e2e-sidebar.sh serves web/dist)
import { chromium, devices } from "playwright";
import { treeFaults } from "./tree-lines.mjs";

const [base, shots] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});

/** Where a row's first mark (icon, avatar, dot) and its label start, its height and font size. */
const measure = (row) =>
	row.evaluate((el) => {
		const lbl = el.querySelector(".lbl");
		const mark = [...el.querySelectorAll("svg, img, i, .side-slot, .agent-glyph, .gh-owner")].find((m) => m.getBoundingClientRect().width > 0 && !m.closest(".lbl"));
		const r = el.getBoundingClientRect();
		return { mark: mark ? Math.round(mark.getBoundingClientRect().left) : null, label: Math.round(lbl.getBoundingClientRect().left), top: r.top, bottom: r.bottom, height: Math.round(r.height), size: parseFloat(getComputedStyle(lbl).fontSize) };
	});

const same = (xs) => xs.every((x) => x !== null && Math.abs(x - xs[0]) <= 1);

async function sidebar(name, device, phone, scheme = "light") {
	const ctx = await browser.newContext({ ...device, colorScheme: scheme });
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `${name}: page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	if (phone) await p.getByRole("button", { name: "Open menu" }).click();
	const side = p.locator("#side-nav");
	// Workflows, schedules and GitHub arrive a moment after a load.
	await side.getByRole("link", { name: /Inbox triage/ }).waitFor();
	await side.getByRole("button", { name: /^All schedules/ }).waitFor();
	await side.getByRole("button", { name: "Show Needs you" }).click();
	await side.getByRole("button", { name: /^Show .*'s agents$/ }).first().click();

	// Top level: outside every section.
	const top = await measure(side.getByRole("button", { name: "Settings" }));
	const items = {
		repo: side.locator(".repo-row").first(),
		workflow: side.getByRole("link", { name: /Inbox triage/ }),
		host: side.getByRole("button", { name: /workstation/ }),
		github: side.getByRole("link", { name: /^Needs you/ }),
		schedules: side.getByRole("button", { name: /^All schedules/ }),
	};
	const children = {
		agent: side.locator("[data-agent]").first(),
		pr: side.locator("#gh-side-needs a").first(),
		schedule: side.getByRole("button", { name: /^Morning test run/ }),
	};
	const it = {};
	for (const [k, l] of Object.entries(items)) it[k] = await measure(l);
	const ch = {};
	for (const [k, l] of Object.entries(children)) ch[k] = await measure(l);
	const at = (o, f) => Object.entries(o).map(([k, v]) => `${k} ${v[f]}`).join(", ");

	check(same(Object.values(it).map((v) => v.mark)), `${name}: every item's icon starts in one column (${at(it, "mark")})`);
	check(it.repo.mark - top.mark >= 20, `${name}: items in a section sit indented from the top level (${it.repo.mark} vs ${top.mark})`);
	check(same(Object.values(it).map((v) => v.label)), `${name}: every item's label starts in one column (${at(it, "label")})`);
	check(Object.values(ch).every((v) => Math.abs(v.mark - it.repo.label) <= 1), `${name}: a child's icon starts where its parent's label does, ${it.repo.label} (${at(ch, "mark")})`);
	check(same(Object.values(ch).map((v) => v.label)), `${name}: every child's label starts in one column (${at(ch, "label")})`);
	check(Object.values(ch).every((v) => v.size < it.repo.size), `${name}: child labels are smaller than item labels (${at(ch, "size")} vs ${it.repo.size})`);
	if (!phone) check(Object.values(it).every((v) => v.height >= 28 && v.height <= 32), `${name}: item rows are about 30px tall (${at(it, "height")})`);

	const heads = await side.locator("h2.nav-sec").evaluateAll((hs) =>
		hs.map((h) => {
			const btn = h.querySelector(".nav-sec-btn");
			const body = h.closest(".side-sec").querySelector(".side-sec-body");
			const row = body.querySelector(".side-item .lbl");
			const caret = btn.querySelector(".more-chevron");
			const text = document.createRange();
			text.selectNodeContents(btn.querySelector(".nav-sec-label"));
			const prev = h.closest(".side-sec").previousElementSibling.getBoundingClientRect();
			return {
				name: btn.textContent.trim(),
				icons: [...btn.querySelectorAll("svg")].filter((s) => !s.closest(".more-chevron")).map((s) => Math.round(s.getBoundingClientRect().left)),
				label: Math.round(text.getBoundingClientRect().left),
				weight: getComputedStyle(btn).fontWeight,
				size: parseFloat(getComputedStyle(btn).fontSize),
				caretEnd: Math.round(h.getBoundingClientRect().right - caret.getBoundingClientRect().right),
				color: getComputedStyle(btn).color,
				itemColor: row ? getComputedStyle(row).color : null,
				above: Math.round(h.getBoundingClientRect().top - prev.bottom),
			};
		}),
	);
	check(heads.length >= 5, `${name}: ${heads.length} section labels`);
	for (const h of heads) {
		check(h.icons.length === 1 && Math.abs(h.icons[0] - top.mark) <= 1, `${name}: the "${h.name}" icon sits in the top-level icon column (${h.icons} vs ${top.mark})`);
		check(Math.abs(h.label - it.repo.mark) <= 1, `${name}: "${h.name}"'s items start where its text does (${it.repo.mark} vs ${h.label})`);
		check(h.size > it.repo.size, `${name}: the "${h.name}" heading (${h.size}px) is a size over its items (${it.repo.size}px)`);
		check(h.itemColor === null || h.color !== h.itemColor, `${name}: "${h.name}" is full ink, its items muted (${h.color} vs ${h.itemColor})`);
		check(h.name[0] === h.name[0].toUpperCase() && h.name.slice(1) !== h.name.slice(1).toUpperCase(), `${name}: "${h.name}" is sentence case`);
		check(h.caretEnd >= 0 && h.caretEnd <= 12, `${name}: the "${h.name}" caret sits at the right edge (${h.caretEnd}px in)`);
		check(h.above >= 12 && h.above <= 20, `${name}: ${h.above}px of space above "${h.name}"`);
	}
	const rows = [it.workflow, await measure(side.getByRole("link", { name: /Work inbox/ }))];
	check(rows[1].top - rows[0].bottom <= 4, `${name}: items in a section sit close together (${Math.round(rows[1].top - rows[0].bottom)}px apart)`);

	// The tree lines: each section's items off a line from its heading's icon, each item's children off a line from the item's icon.
	for (const [what, arg, least] of [
		["section", { list: "#side-nav .side-sec-body > .tree-children", head: [".side-sec", ".nav-sec-icon"] }, 6],
		["item", { list: "#side-nav :is(.repo, .side-group) > .tree-children", head: [":is(.repo, .side-group)", ".side-item > svg"] }, 3],
	]) {
		const tree = await p.evaluate(treeFaults, arg);
		check(tree.seen >= least, `${name}: ${tree.seen} ${what} groups hang off tree lines`);
		for (const b of tree.bad) check(false, `${name}: ${b}`);
	}

	if (shots) await p.screenshot({ path: `${shots}/sidebar-${name}.png` });

	// Folding a section is remembered across a reload.
	await side.getByRole("button", { name: "Hosts", exact: true }).click();
	check(!(await items.host.isVisible()), `${name}: clicking the Hosts label folds it`);
	await p.goto(`${base}/?demo=agents`); // the demo drops ?demo from the address once loaded
	if (phone) await p.getByRole("button", { name: "Open menu" }).click();
	// Folds are kept per user, and the user is known a moment after a load.
	const folded = await side.locator('h2 button[aria-expanded="false"]', { hasText: /^Hosts$/ }).waitFor({ timeout: 3000 }).then(() => true, () => false);
	check(folded, `${name}: Hosts stays folded after a reload`);
	if (!phone) {
		// The icon rail: no headings, every row's icon in one centred column.
		await p.getByRole("button", { name: "Collapse sidebar" }).click();
		const rail = await side.locator(".side-item:visible > :first-child:not(.host-avatar)").evaluateAll((s) => s.map((e) => Math.round(e.getBoundingClientRect().left)));
		check(rail.length > 5 && same(rail), `${name}: collapsed, every icon sits in one column (${[...new Set(rail)]})`);
		await p.getByRole("button", { name: "Expand sidebar" }).click();
	}
	await ctx.close();
}

await sidebar("desktop", { viewport: { width: 1280, height: 1100 } }, false);
await sidebar("desktop-dark", { viewport: { width: 1280, height: 1100 } }, false, "dark");
await sidebar("phone", { ...devices["iPhone 13"], defaultBrowserType: undefined }, true);

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
