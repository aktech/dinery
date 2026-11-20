// New agent's Repository field is a search while typing: owner/name
// suggestions and never an error, in the field or in the action bar. Leaving
// the field with a plain word gives a quiet hint, not an error; a bad address
// shows its error only then; a typed owner/name becomes a chip.
// Usage: node repo-search.mjs <base-url> <out-dir>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base, out] = process.argv.slice(2);
const launch = process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {};
const variants = [
	{ name: "phone-light", viewport: { width: 390, height: 844 }, scheme: "light" },
	{ name: "desktop-light", viewport: { width: 1440, height: 900 }, scheme: "light" },
	{ name: "desktop-dark", viewport: { width: 1440, height: 900 }, scheme: "dark" },
];
const failures = [];
const check = (v, ok, what) => ok || failures.push(`${v.name}: ${what}`);

const browser = await chromium.launch(launch);
for (const v of variants) {
	const ctx = await browser.newContext({ viewport: v.viewport, colorScheme: v.scheme });
	const page = await ctx.newPage();
	page.on("pageerror", (e) => failures.push(`${v.name}: page error ${e.message}`));
	await page.goto(`${base}/?demo=agents`);
	await page.locator(".shell-body").waitFor();
	await page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "new" }, replace: false } })));
	const field = page.locator("#repo");
	await field.waitFor();
	await page.locator("#repo[role=combobox]").waitFor();
	const errors = () => page.locator(".field-error").count();
	const barSays = async () => ((await page.locator(".start-blocker").count()) ? await page.locator(".start-blocker").innerText() : "");

	// A word that matches: owner/name suggestions, no error.
	await field.click();
	await field.pressSequentially("web");
	const options = await page.locator("#repo-options [role=option]").allInnerTexts();
	check(v, options.some((t) => t.includes("example-org/web")), `typing "web" suggests ${JSON.stringify(options)}`);
	check(v, (await errors()) === 0, `typing "web" shows an error`);
	await page.screenshot({ path: `${out}/${v.name}-typing.png` });

	// A word that matches nothing: no error while typing, nor after leaving the field.
	await field.fill("");
	await field.pressSequentially("acme");
	check(v, (await errors()) === 0, `typing "acme" shows an error`);
	check(v, (await field.getAttribute("aria-invalid")) === null, `typing "acme" marks the field invalid`);
	check(v, !/repository/i.test(await barSays()), `typing "acme" blocks start: ${await barSays()}`);
	await page.locator("#prompt, textarea").first().click();
	check(v, (await errors()) === 0, `leaving "acme" shows an error`);
	const hint = await page.locator("#repo-hint").innerText();
	check(v, /No repository matches acme/.test(hint), `leaving "acme" hints ${JSON.stringify(hint)}`);
	check(v, !/repository/i.test(await barSays()), `leaving "acme" blocks start: ${await barSays()}`);
	await page.screenshot({ path: `${out}/${v.name}-no-match.png` });

	// A half-typed address is not checked while typing; leaving the field checks it.
	await field.fill("");
	await field.pressSequentially("example.com/team/api");
	check(v, (await errors()) === 0, "typing an address shows an error before leaving the field");
	await page.locator("#prompt, textarea").first().click();
	check(v, (await errors()) === 1, "leaving a bad address shows no error");
	check(v, /repository/i.test(await barSays()), `a bad address does not block start: ${await barSays()}`);
	await page.screenshot({ path: `${out}/${v.name}-bad.png` });
	const remove = page.getByRole("button", { name: /^Remove / });
	check(v, (await remove.count()) === 1, "a bad address left the field without becoming a chip to fix");
	if (await remove.count()) await remove.first().click();

	// owner/name typed and Enter: the listed repository as a chip.
	await field.fill("");
	await field.pressSequentially("alice/api");
	await field.press("Enter");
	const chips = await page.locator('[aria-label="Chosen repositories"] .chip').allInnerTexts();
	check(v, chips.some((t) => t.includes("alice/api")), `Enter on alice/api chose ${JSON.stringify(chips)}`);
	check(v, (await errors()) === 0, "Enter on alice/api shows an error");
	await ctx.close();
}
await browser.close();
if (failures.length) {
	console.error(failures.join("\n"));
	process.exit(1);
}
console.log("repo search: ok");
