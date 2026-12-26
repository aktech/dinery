// Direction 4's machines card (look-art.tsx Cells): every machine's agents sit on one line at any width, the ones that
// do not fit counted as "+N", and nothing is clipped. On the demo data (?demo=agents&look=4) at 1440, 1024 and 390.
// The count of a machine with 30 agents is checked in src/look-bays.test.ts (fitCells).
// Usage: node tactile-cells.mjs <base-url>
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
for (const width of [1440, 1024, 390]) {
	const p = await browser.newPage({ viewport: { width, height: 900 } });
	await p.goto(`${base}/?demo=agents&look=4`);
	await p.locator(".app").waitFor();
	await p.waitForTimeout(800);
	const rows = await p.evaluate(() =>
		[...document.querySelectorAll(".tx-cells")].filter((e) => e.getClientRects().length).map((e) => {
			const kids = [...e.children].map((k) => k.getBoundingClientRect());
			const box = e.getBoundingClientRect();
			return { lines: new Set(kids.map((k) => Math.round(k.top + k.height / 2))).size, inside: kids.every((k) => k.right <= box.right + 0.5 && k.left >= box.left - 0.5) };
		}),
	);
	for (const [i, r] of rows.entries()) check(r.lines === 1 && r.inside, `${width}px: machine ${i + 1}'s cells are on one line, inside its row`);
	if (!rows.length) console.log(`     ${width}px: the machines card is not shown at this width`);
	await p.close();
}
await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
