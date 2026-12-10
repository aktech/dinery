import { test } from "node:test";
import assert from "node:assert/strict";
import { countChange, hoverVars, sliderVars } from "./motion.ts";

test("the sliding line sits under the active tab", () => {
	assert.deepEqual(sliderVars({ offsetLeft: 48, offsetWidth: 72 }), { "--tab-x": "48px", "--tab-w": "72" });
});

test("the line is hidden when no tab is active", () => {
	assert.deepEqual(sliderVars(null), { "--tab-w": "0" });
});

test("the hover highlight sits under the tab or row the pointer is over, and hides when it leaves", () => {
	assert.deepEqual(hoverVars({ offsetLeft: 48, offsetWidth: 72, offsetTop: 10, offsetHeight: 40 }), { "--hov-x": "48px", "--hov-w": "72px", "--hov-y": "10px", "--hov-h": "40px", "--hov-on": "1" });
	assert.deepEqual(hoverVars(null), { "--hov-on": "0" });
});

test("a value's change count starts at 0, holds while it stays the same, and rises each time it changes", () => {
	let c = countChange(null, "working");
	assert.equal(c.n, 0);
	c = countChange(c, "working");
	assert.equal(c.n, 0);
	c = countChange(c, "needs");
	assert.equal(c.n, 1);
	c = countChange(c, "working");
	assert.equal(c.n, 2);
});
