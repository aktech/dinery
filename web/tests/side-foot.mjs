// The sidebar's foot (the machines card, Profile and Settings) stays pinned to the bottom while the rows above it
// scroll; on a short window no row may show through it. Each design direction, light and dark, on the demo data
// (?demo=agents) at 1176 x 760, the size the landing page frames the app at.
// Usage: node side-foot.mjs <base-url>   (serve web/dist)
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const scheme of ["light", "dark"]) {
	const ctx = await browser.newContext({ viewport: { width: 1176, height: 760 }, colorScheme: scheme });
	await ctx.addInitScript((t) => localStorage.setItem("dine.theme", t), scheme);
	const p = await ctx.newPage();
	for (const look of [1, 2, 3, 4]) {
		await p.goto(`${base}/?demo=agents&look=${look}`);
		await p.locator("#side-nav .side-foot").waitFor();
		await p.waitForTimeout(400);
		const r = await p.evaluate(() => {
			const foot = document.querySelector("#side-nav .side-foot").getBoundingClientRect();
			const shown = [];
			for (const item of document.querySelectorAll("#side-nav .nav .side-item")) {
				const b = item.getBoundingClientRect();
				if (b.bottom <= foot.top || b.top >= foot.bottom || b.height === 0) continue;
				// A row under the foot is hidden only if the foot, not the row, paints at the row's middle.
				const top = document.elementFromPoint(b.left + b.width / 2, Math.max(b.top, foot.top) + 2);
				const pixel = getComputedStyle(document.querySelector("#side-nav .side-foot")).backgroundColor;
				const clear = pixel === "transparent" || /rgba\(.*,\s*0\)$/.test(pixel);
				if (item.contains(top) || clear) shown.push(item.innerText.trim());
			}
			return shown;
		});
		check(r.length === 0, `look ${look}, ${scheme}: no sidebar row shows through the foot${r.length ? ` (shows: ${r.join(", ")})` : ""}`);
	}
	await ctx.close();
}
await browser.close();
if (failures.length) {
	console.log(`${failures.length} failed`);
	process.exit(1);
}
