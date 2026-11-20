// The Hosts page on the demo data (?demo=agents, and ?demo=states for a machine too old to name its OS), at desktop,
// wide and phone widths: the cards are an even grid inside the page (no sideways scroll, every card the same width,
// every card inside the viewport), each machine that names its OS shows its logo (its image loaded) and a line such as "Ubuntu 24.04",
// and a machine that does not keeps its letter tile.
// Usage: node hosts-cards.mjs <base-url>
// CHROMIUM=/path/to/chromium uses that browser instead of Playwright's own.
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};
const WANT = { workstation: "Ubuntu 24.04", studio: "macOS 15.6", "cloud-vm": "Debian 12", rack: "Fedora 41" };

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const scenario of ["agents", "states"]) {
	for (const w of [1440, 1900, 390]) {
		const at = `${scenario} at ${w}px`;
		const p = await browser.newPage({ viewport: { width: w, height: 900 } });
		await p.goto(`${base}/?demo=${scenario}`);
		await p.waitForFunction(() => document.querySelector(".main"));
		await p.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "hosts" }, replace: false } })));
		await p.locator(".host-card").first().waitFor();
		await p.waitForFunction(() => [...document.querySelectorAll(".host-tile img")].every((i) => i.complete));
		const seen = await p.evaluate(() => ({
			vw: document.documentElement.clientWidth,
			sw: document.documentElement.scrollWidth,
			cards: [...document.querySelectorAll(".host-card")].map((c) => {
				const r = c.getBoundingClientRect();
				return { name: c.querySelector(".host-card-name").textContent, l: r.left, r: r.right, w: Math.round(r.width), logo: !!c.querySelector(".host-tile .os-mark"), drawn: [...c.querySelectorAll(".host-tile .os-mark img")].every((i) => i.complete && i.naturalWidth > 0), letter: c.querySelector(".host-tile:not(.os)")?.textContent.trim() ?? null, os: c.querySelector(".host-card-os")?.textContent ?? null };
			}),
		}));
		check(seen.sw <= seen.vw, `${at}: the page does not scroll sideways (${seen.sw} in ${seen.vw})`);
		check(seen.cards.every((c) => c.l >= 0 && c.r <= seen.vw), `${at}: every card is inside the viewport`);
		check(new Set(seen.cards.map((c) => c.w)).size === 1, `${at}: every card is the same width (${[...new Set(seen.cards.map((c) => c.w))].join(", ")})`);
		for (const c of seen.cards) {
			if (WANT[c.name]) check(c.logo && c.drawn && c.os === WANT[c.name], `${at}: ${c.name} shows its OS logo and "${WANT[c.name]}" (${c.logo ? (c.drawn ? "logo" : "logo not drawn") : "no logo"}, ${c.os})`);
			else check(!c.logo && c.letter === c.name[0].toUpperCase() && c.os === null, `${at}: ${c.name}, which names no OS, keeps its letter tile (${c.letter})`);
		}
		await p.close();
	}
}
await browser.close();
if (failures.length) {
	console.error(`\n${failures.length} failed`);
	process.exit(1);
}
