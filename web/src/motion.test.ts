import { test } from "node:test";
import assert from "node:assert/strict";
import { countChange, hoverVars, layoutShift, sliderVars } from "./motion.ts";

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

test("a list's change: rows that stayed and moved say how far, new rows arrive, gone rows leave from where they were", () => {
	const before = new Map([
		["a", { x: 0, y: 0 }],
		["b", { x: 0, y: 64 }],
		["c", { x: 0, y: 128 }],
	]);
	// b was deleted, d arrived at the top: a and c move down and up.
	const after = new Map([
		["d", { x: 0, y: 0 }],
		["a", { x: 0, y: 64 }],
		["c", { x: 0, y: 128 }],
	]);
	assert.deepEqual(layoutShift(before, after), { moved: [{ key: "a", dx: 0, dy: -64 }], arrived: ["d"], left: [{ key: "b", x: 0, y: 64 }] });
});

test("a row that moved less than a pixel does not move", () => {
	assert.deepEqual(layoutShift(new Map([["a", { x: 0, y: 10 }]]), new Map([["a", { x: 0.4, y: 10.5 }]])), { moved: [], arrived: [], left: [] });
});
