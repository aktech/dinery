import { test } from "node:test";
import assert from "node:assert/strict";
import { SHADES, emberFrom, emberForKey, tokens } from "./ember.ts";
import { contrast, hex } from "./grad-paint.ts";

test("38 named shades, the brand's ember first", () => {
	assert.equal(SHADES.length, 38);
	assert.deepEqual(SHADES[0], { name: "Ember", hex: "#ff6b3d" });
	assert.equal(new Set(SHADES.map((s) => s.name)).size, 38);
	assert.equal(new Set(SHADES.map((s) => s.hex)).size, 38);
});

test("the address picks a shade, then this browser's choice, then the first", () => {
	assert.equal(emberFrom("?demo=agents&ember=4", "2"), 4);
	assert.equal(emberFrom("?demo=agents", "2"), 2);
	assert.equal(emberFrom("", null), 1);
	assert.equal(emberFrom("?ember=38", null), 38);
	assert.equal(emberFrom("?ember=39", "0"), 1);
});

test("Shift with a digit 1 to 9 picks a shade by its key, whatever the layout prints", () => {
	assert.equal(emberForKey({ code: "Digit3", shiftKey: true }), 3);
	assert.equal(emberForKey({ code: "Digit8", shiftKey: true }), 8);
	assert.equal(emberForKey({ code: "Digit3", shiftKey: false }), null);
	assert.equal(emberForKey({ code: "Digit9", shiftKey: true }), 9);
	assert.equal(emberForKey({ code: "Digit0", shiftKey: true }), null);
	assert.equal(emberForKey({ code: "KeyA", shiftKey: true }), null);
});

for (const [i, s] of SHADES.entries())
	for (const scheme of ["light", "dark"] as const)
		test(`${i + 1} ${s.name}, ${scheme}: words on it and the ember text hold AA`, () => {
			const t = tokens(s.hex, scheme);
			assert.equal(t["--ember"], s.hex);
			assert.ok(contrast(hex(t["--ember-on"]), hex(s.hex)) >= 4.5, "words on the ember");
			assert.ok(contrast(hex(t["--ember-on"]), hex(t["--ember-hover"])) >= 4.5, "words on its hover");
			const ground = scheme === "light" ? ["#efe8da", "#e8e0d0", "#f6f1e7"] : ["#211c15", "#2a241b", "#2e281f"];
			for (const g of ground) assert.ok(contrast(hex(t["--ember-text"]), hex(g)) >= 4.5, `ember text on ${g}`);
			assert.ok(contrast(hex(t["--ember-glow"]), hex("#1f1a14")) >= 4.5, "ember text on the room's ink");
			assert.equal(t["--accent"], t["--ember"]);
			assert.equal(t["--accent-ink"], t["--ember-on"]);
		});
