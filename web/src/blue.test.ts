import { test } from "node:test";
import assert from "node:assert/strict";
import { BLUES, GROUNDS, blueFrom, tokens } from "./blue.ts";
import { contrast, hex } from "./grad-paint.ts";

test("12 named blues, each its own", () => {
	assert.equal(BLUES.length, 12);
	assert.equal(new Set(BLUES.map((s) => s.name)).size, 12);
	assert.equal(new Set(BLUES.map((s) => s.hex)).size, 12);
});

test("the address picks a blue, then this browser's choice, then the first", () => {
	assert.equal(blueFrom("?demo=agents&blue=4", "2"), 4);
	assert.equal(blueFrom("?demo=agents", "2"), 2);
	assert.equal(blueFrom("", null), 1);
	assert.equal(blueFrom("?blue=12", null), 12);
	assert.equal(blueFrom("?blue=13", "0"), 1);
});

test("with nothing chosen, the default blue", () => {
	assert.equal(blueFrom("?demo=agents", null, 11), 11);
	assert.equal(blueFrom("?demo=agents", "3", 11), 3);
});

for (const [i, s] of BLUES.entries())
	for (const scheme of ["light", "dark"] as const)
		test(`${i + 1} ${s.name}, ${scheme}: words on it, the blue text and words on the tint hold AA`, () => {
			const t = tokens(s.hex, scheme);
			assert.equal(t["--blue"], s.hex);
			assert.ok(contrast(hex(t["--blue-on"]), hex(s.hex)) >= 4.5, "words on the blue");
			for (const g of GROUNDS[scheme]) assert.ok(contrast(hex(t["--blue-text"]), hex(g)) >= 4.5, `blue text on ${g}`);
			assert.ok(contrast(hex(t["--blue-tint-ink"]), hex(t["--blue-tint"])) >= 4.5, "words on the tint");
			assert.ok(contrast(hex(t["--blue-deep"]), hex(t["--blue-tint"])) >= 4.5, "the deep blue on the tint");
			// No ember is left in the direction: its tokens follow the blue.
			assert.equal(t["--ember"], s.hex);
			assert.equal(t["--accent-text"], t["--blue-text"]);
		});
