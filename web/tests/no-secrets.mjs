// No page shows a credential's full identifier. The demo data (?demo=agents)
// holds an AWS access key id, an Azure client id, SSH key fingerprints and
// Google OAuth client ids; every page that names credentials (Settings >
// Credentials and Connectors, New agent with every account given, the
// starting screen, the agent page, Ctrl K, notifications) is read whole,
// hidden details and attributes included, and none of them may appear there
// beyond its last 4 characters.
// Usage: node no-secrets.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";
import { settings } from "./settings-nav.mjs";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const LEAKS = [
	[/(AKIA|ASIA)[A-Z0-9]{16}/, "an AWS access key id"],
	[/SHA256:[A-Za-z0-9+/]{20,}/, "an SSH key fingerprint"],
	[/[0-9]+-[a-z0-9-]+\.apps\.googleusercontent\.com/, "a Google OAuth client id"],
	[/11111111-2222-3333-4444-555555555555/, "an Azure client id"],
];
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);

/** Opens New agent with every account switched on and starts it: the starting screen lists them all. */
async function startWithAll(p) {
	await go(p, { name: "new" });
	await p.locator("#prompt").fill("Check the buckets");
	const access = p.locator(".disclosure-head", { hasText: "Access" }).first();
	if ((await access.getAttribute("aria-expanded")) === "false") await access.click();
	// Each switch re-renders the list, so take the next one afresh every time.
	for (let i = 0; i < 40; i++) {
		const next = p.locator('.content input.switch:is([aria-label^="Give the agent AWS"], [aria-label^="Give the agent Azure"], [aria-label^="Give the agent Google Cloud"], [aria-label^="Give the agent SSH"]):not(:checked):not(:disabled)').first();
		if (!(await next.count())) break;
		await next.check();
	}
	await shot(p, "new-agent-access");
	await p.getByRole("button", { name: /Start agent/ }).click();
	await p.locator(".boot-access").waitFor();
}

const pages = [
	{ name: "credentials", open: (p) => settings(p, "credentials") },
	{ name: "connectors", open: (p) => settings(p, "connectors") },
	{ name: "starting", open: startWithAll },
	{ name: "agent", open: async (p) => (await startWithAll(p), await p.waitForTimeout(3000)) },
	{ name: "palette", open: async (p) => (await p.keyboard.press("Control+k"), await p.keyboard.type("aws")) },
	{ name: "notifications", open: (p) => settings(p, "notifications") },
];

let page;
const shot = (p, name) => p.screenshot({ path: `${out}/no-secrets-${name}.png` });
const failures = [];
const browser = await chromium.launch(launch);
page = await (await browser.newContext({ viewport: { width: 1280, height: 860 } })).newPage();
for (const s of pages) {
	await page.goto(`${base}/?demo=agents`);
	await page.waitForLoadState("networkidle");
	await s.open(page);
	await page.waitForTimeout(600);
	// Every row's details, even folded ones.
	for (const d of await page.locator("details:not([open])").all()) await d.evaluate((e) => (e.open = true)).catch(() => {});
	const html = await page.evaluate(() => document.documentElement.outerHTML);
	await shot(page, s.name);
	const found = LEAKS.filter(([re]) => re.test(html)).map(([re, what]) => `${what} (${html.match(re)[0]})`);
	// The starting screen names each account as its person did, with its tags.
	if (s.name === "starting") {
		const aws = (await page.locator('.boot-cred-list[aria-label="AWS"] .boot-cred-name').allTextContents()).join(", ");
		if (!aws.includes("acme-dev")) found.push(`no "acme-dev" under AWS, it lists "${aws}"`);
		if (!(await page.locator(".boot-access .tag-pill", { hasText: "work" }).count())) found.push("no tag badges on the starting screen");
	}
	for (const f of found) failures.push(`${s.name}: shows ${f}`);
	console.log(`${found.length ? "FAIL" : "ok  "} ${s.name}${found.length ? `: ${found.join("; ")}` : ""}`);
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} identifier(s) shown in full`);
	process.exit(1);
}
