// Avatars when GitHub's avatar host fails (offline, a firewall, an owner GitHub does not know), on the demo data
// (?demo=agents): every place that draws a repository owner or a GitHub account (the agents list's group headers and
// rows, an agent's header, New agent's repository chips, a pull request's page) shows either the picture or its fallback, the
// owner's initial on a tinted tile, never a broken image. The demo's own orgs show their logos with no request at all.
// Usage: node avatars.mjs <base-url>   (scripts/e2e-avatars.sh serves web/dist)
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
await ctx.addInitScript(() => localStorage.setItem("dine.theme", "light"));
// Every request for a GitHub avatar fails, as it does offline.
const asked = [];
await ctx.route(/^https:\/\/avatars\.githubusercontent\.com\//, (r) => {
	asked.push(r.request().url());
	return r.abort("internetdisconnected");
});
const p = await ctx.newPage();
p.on("pageerror", (e) => check(false, `page error: ${e.message}`));
const go = (view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);

/** The page's visible images that failed (a broken image), and its visible avatars by kind. */
const avatars = () =>
	p.evaluate(async () => {
		// Lazy images load once they are near the screen: bring each one in, then let it settle.
		for (const img of document.querySelectorAll("img")) img.loading = "eager";
		await new Promise((r) => setTimeout(r, 800));
		const shown = (e) => {
			const r = e.getBoundingClientRect();
			return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== "hidden";
		};
		const imgs = [...document.querySelectorAll("img")].filter(shown);
		return {
			broken: imgs.filter((i) => i.complete && i.naturalWidth === 0).map((i) => `${i.className || "img"} ${(i.getAttribute("src") ?? "(no src)").slice(0, 60)}`),
			pictures: imgs.filter((i) => /user-avatar/.test(i.className) && i.naturalWidth > 0).length,
			tiles: [...document.querySelectorAll("span.user-avatar")].filter(shown).map((s) => s.textContent.trim()),
		};
	});

const noBroken = async (where) => {
	const a = await avatars();
	check(a.broken.length === 0, `${where}: no broken image (${a.broken.join("; ")})`);
	return a;
};

await p.goto(`${base}/?demo=agents&usage=still`);
await p.locator("[data-agent]").first().waitFor();
const list = await noBroken("agents list");
check(list.pictures > 0, `agents list: the repository groups show their owners' logos (${list.pictures})`);

await go({ name: "agent", machine: "m-workstation", agent: "c9d0e1f2:0" });
await p.locator(".page-bar .term-sub").waitFor();
await noBroken("agent header");
check(await p.locator(".page-bar .term-sub img.user-avatar").first().isVisible(), "agent header: the repository's owner shows its logo");

await go({ name: "new" });
await p.getByLabel("Prompt").waitFor();
if (!(await p.getByLabel("Repository").count())) await p.getByRole("button", { name: "Add repository" }).click();
for (const repo of ["https://github.com/acme/web", "https://github.com/unknown-owner/tool"]) {
	await p.getByLabel("Repository").fill(repo);
	await p.keyboard.press("Enter");
}
await p.waitForTimeout(500);
const chips = await noBroken("New agent's repository chips");
check(chips.tiles.includes("U"), `New agent: an owner whose picture fails shows its initial on a tile (${chips.tiles.join(", ")})`);

// A pull request's page names its repository's owner with its picture.
for (const [repo, number, want] of [["acme/api-server", 142, "logo"], ["octocat/dotfiles", 3, "tile"]]) {
	await go({ name: "github-pr", repo, number });
	await p.locator(".gh-pull-sub").waitFor();
	const pr = await noBroken(`pull request ${repo}#${number}`);
	const owner = await p.locator(".gh-pull-sub .user-avatar").first().evaluate((e) => (e.tagName === "IMG" ? "logo" : "tile"));
	check(owner === want, `pull request ${repo}#${number}: the owner shows as its ${want} (${owner}, tiles ${pr.tiles.join(", ")})`);
}

const demoOrgs = asked.filter((u) => /githubusercontent\.com\/(acme|example-org|alice)\b/.test(u));
check(demoOrgs.length === 0, `the demo's own orgs never ask GitHub for a picture (${demoOrgs.join(", ")})`);

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
