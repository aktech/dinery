// The README's screenshots, from the demo data (?demo=...): the iPhone app at 402 x 874 at 3x (an iPhone 16 Pro, with
// its 62 px status bar and 34 px home bar as the app pads for them, a drawn status bar and home indicator) and the
// desktop at 1440 x 900 at 2x, light and dark (the app's own theme setting). Saved as webp, encoded by the browser itself.
// Usage: node readme-shots.mjs <base-url> <out-dir>   (scripts/readme-shots.sh serves web/dist and runs it)
// CHROMIUM names a Chromium binary when Playwright's own is not installed; ONLY picks variants (see the end).
import { chromium } from "playwright";
import { writeFileSync } from "node:fs";

const [base, out] = process.argv.slice(2);
const TOP = 62;
const BOTTOM = 34;
const QUALITY = 0.85;

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM || undefined, args: ["--disable-dev-shm-usage", "--disable-gpu"] });
const failures = [];

/** A status bar (9:41, signal, wifi, battery), the Dynamic Island and the home indicator, drawn over the page where
 * iOS draws them; the page underneath is padded for them as in the app. Black or white, as iOS picks: by the colour
 * of the page under each (see `tint`). */
const DEVICE_CHROME = `
<div data-shot-chrome="top" style="position:fixed;inset:0 0 auto 0;height:${TOP}px;z-index:2147483647;pointer-events:none;font:600 17px/1 -apple-system,'SF Pro Text','Inter','Helvetica Neue',sans-serif">
	<span style="position:absolute;left:51px;top:23px;letter-spacing:-0.2px">9:41</span>
	<div style="position:absolute;left:50%;top:11px;width:126px;height:37px;margin-left:-63px;border-radius:19px;background:#000"></div>
	<svg style="position:absolute;right:30px;top:24px" width="78" height="13" viewBox="0 0 78 13" fill="currentColor">
		<rect x="0" y="9" width="3" height="4" rx="1"/><rect x="5" y="6.5" width="3" height="6.5" rx="1"/><rect x="10" y="4" width="3" height="9" rx="1"/><rect x="15" y="1" width="3" height="12" rx="1"/>
		<path d="M30.5 3.2a9.6 9.6 0 0 1 6.8 2.8l1.2-1.2a11.3 11.3 0 0 0-16 0l1.2 1.2a9.6 9.6 0 0 1 6.8-2.8Zm0 3.4a6.2 6.2 0 0 1 4.4 1.8l1.2-1.2a7.9 7.9 0 0 0-11.2 0l1.2 1.2a6.2 6.2 0 0 1 4.4-1.8Zm0 3.4c.8 0 1.5.3 2 .8L30.5 13 28.5 10.8c.5-.5 1.2-.8 2-.8Z"/>
		<rect x="46.5" y="0.5" width="25" height="12" rx="3.8" fill="none" stroke="currentColor" stroke-opacity=".4"/>
		<rect x="48.5" y="2.5" width="21" height="8" rx="2.2"/>
		<path d="M73 4.5v4c.8-.3 1.3-1.1 1.3-2s-.5-1.7-1.3-2Z" fill-opacity=".4"/>
	</svg>
</div>
<div data-shot-chrome="bottom" style="position:fixed;left:50%;bottom:8px;width:144px;height:5px;margin-left:-72px;border-radius:3px;background:currentColor;z-index:2147483647;pointer-events:none"></div>`;

/** Sets the drawn status bar and home indicator black on a light page and white on a dark one, by the background under
 * each. Also draws Claude Code's ⎿ as └ in the terminal: no font here has ⎿ (an iPhone's does), and it would show as a box. */
const tint = (page) =>
	page.evaluate(() => {
		const bgAt = (x, y) => {
			for (let e = document.elementsFromPoint(x, y).find((e) => !e.closest("[data-shot-chrome]")); e; e = e.parentElement) {
				const m = getComputedStyle(e).backgroundColor.match(/[\d.]+/g)?.map(Number);
				if (m && (m.length < 4 || m[3] > 0.5)) return m;
			}
			return [255, 255, 255];
		};
		const light = ([r, g, b]) => 0.2126 * r + 0.7152 * g + 0.0722 * b > 140;
		for (const [where, y] of [["top", 40], ["bottom", innerHeight - 10]]) {
			const el = document.querySelector(`[data-shot-chrome="${where}"]`);
			if (el) el.style.color = light(bgAt(innerWidth / 2 + 120, y)) ? "#000" : "#fff";
		}
		for (const row of document.querySelectorAll(".xterm-rows span"))
			if (row.textContent.includes("\u23bf")) row.textContent = row.textContent.replaceAll("\u23bf", "\u2514");
	});

/** The page as webp, its corners rounded to `radius` CSS px (0: square). */
async function save(page, name, radius) {
	await page.evaluate(() => Promise.all(document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {}))));
	await page.waitForTimeout(500);
	await tint(page);
	const png = (await page.screenshot()).toString("base64");
	const enc = await browser.newPage();
	const webp = await enc.evaluate(
		async ([png, radius, q]) => {
			const img = new Image();
			img.src = `data:image/png;base64,${png}`;
			await img.decode();
			const c = document.createElement("canvas");
			c.width = img.width;
			c.height = img.height;
			const g = c.getContext("2d");
			if (radius) {
				g.beginPath();
				g.roundRect(0, 0, c.width, c.height, radius);
				g.clip();
			}
			g.drawImage(img, 0, 0);
			return c.toDataURL("image/webp", q).split(",")[1];
		},
		[png, radius, QUALITY],
	);
	await enc.close();
	const file = `${out}/${name}.webp`;
	writeFileSync(file, Buffer.from(webp, "base64"));
	console.log(`ok ${file} ${Math.round(Buffer.from(webp, "base64").length / 1024)} KB`);
}

const PHONE = {
	viewport: { width: 402, height: 874 },
	deviceScaleFactor: 3,
	isMobile: true,
	hasTouch: true,
	userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148",
};
const DESKTOP = { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 };
// The iPhone display's corner radius, so a phone shot reads as the phone's screen.
const PHONE_RADIUS = 55 * 3;

const openAgent = async (page) => {
	await page.locator("[data-agent]", { hasText: "Migrate the billing tables" }).first().click();
	await page.waitForFunction(() => document.querySelector(".xterm-rows")?.textContent.includes("staging"), null, { timeout: 15_000 });
};
/** Each screen: the demo it opens and what to do there before the shot. */
const SCREENS = {
	agents: ["agents", (page) => page.locator("[data-agent]").first().waitFor()],
	agent: [
		"agents",
		async (page, phone) => {
			await openAgent(page);
			if (phone) await page.locator(".action-pill").waitFor();
		},
	],
	"new-agent": [
		"agents",
		async (page) => {
			await page.locator("[data-agent]").first().waitFor();
			await page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "new" }, replace: false } })));
			await page.getByLabel("Prompt").waitFor();
			// The repository field opens from a button on the form.
			if (!(await page.getByLabel("Repository").count())) await page.getByRole("button", { name: "Add repository" }).click();
			await page.getByLabel("Repository").fill("https://github.com/acme/web");
			await page.getByLabel("Prompt").fill("Add a CONTRIBUTING guide and link it from the README");
			await page.getByLabel("Prompt").blur();
			// Filling the form scrolls it; the shot starts at its heading.
			await page.evaluate(() => {
				scrollTo(0, 0);
				for (const e of document.querySelectorAll("*")) if (e.scrollTop) e.scrollTop = 0;
			});
		},
	],
	host: [
		"agents",
		async (page) => {
			await page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "hosts" }, replace: false } })));
			await page.locator(".host-card", { hasText: "workstation" }).first().click();
			await page.locator("[data-agent]").first().waitFor();
		},
	],
	signin: ["signin", (page) => page.locator("[data-device-key]").first().waitFor()],
};

/** One shot in a page of its own, retried: a renderer short of memory can crash. */
async function shot(device, screen, scheme) {
	const phone = device === "phone";
	const [scenario, steps] = SCREENS[screen];
	for (let attempt = 1; ; attempt++) {
		const ctx = await browser.newContext({ ...(phone ? PHONE : DESKTOP), colorScheme: scheme });
		// The app's own theme setting (it defaults to dark).
		await ctx.addInitScript((t) => localStorage.setItem("dine.theme", t), scheme);
		const page = await ctx.newPage();
		const errors = [];
		page.on("pageerror", (e) => errors.push(e.message));
		try {
			await page.goto(`${base}/?demo=${scenario}`);
			await page.waitForLoadState("networkidle");
			if (phone) {
				// The insets the iOS app gives the page (env(safe-area-inset-*)); Chromium has none, so the tokens are set.
				await page.addStyleTag({ content: `:root, :root[style] { --safe-t: ${TOP}px !important; --safe-b: ${BOTTOM}px !important; --safe-l: 0px !important; --safe-r: 0px !important; }` });
				await page.evaluate((html) => document.body.insertAdjacentHTML("beforeend", html), DEVICE_CHROME);
			}
			await steps(page, phone);
			await save(page, `${device}-${screen}-${scheme}`, phone ? PHONE_RADIUS : 0);
			if (errors.length) failures.push(`${device} ${screen} ${scheme}: ${errors.join("; ")}`);
			await ctx.close();
			return;
		} catch (e) {
			await ctx.close().catch(() => {});
			if (attempt === 3) {
				failures.push(`${device} ${screen} ${scheme}: ${String(e).split("\n")[0]}`);
				return;
			}
			console.log(`retry ${device} ${screen} ${scheme}: ${String(e).split("\n")[0]}`);
		}
	}
}

// ONLY=phone-agents-dark,desktop-agent-light makes just those.
const only = process.env.ONLY?.split(",");
for (const scheme of ["light", "dark"])
	for (const [device, screens] of [["phone", ["agents", "agent", "new-agent", "signin"]], ["desktop", ["agents", "agent", "host"]]])
		for (const screen of screens) if (!only || only.includes(`${device}-${screen}-${scheme}`)) await shot(device, screen, scheme);
await browser.close();
if (failures.length) {
	console.log(failures.join("\n"));
	process.exit(1);
}
