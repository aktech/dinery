import { test } from "node:test";
import assert from "node:assert/strict";
import { click, extend, none, prune, selectAll, tally } from "./selection.ts";

const keys = (s: { keys: ReadonlySet<string> }) => [...s.keys].sort();

test("a click toggles one row and leaves the rest selected", () => {
	const order = ["a", "b", "c"];
	let s = click(none, order, "a", {});
	s = click(s, order, "c", {});
	assert.deepEqual(keys(s), ["a", "c"]);
	s = click(s, order, "a", {});
	assert.deepEqual(keys(s), ["c"]);
});

test("shift+click adds the range from the last clicked row, in the order the list shows now", () => {
	let s = click(none, ["a", "b", "c", "d", "e"], "b", {});
	// The list re-sorts (an agent started working) before the shift+click.
	const now = ["e", "b", "a", "d", "c"];
	s = click(s, now, "d", { shift: true });
	assert.deepEqual(keys(s), ["a", "b", "d"]);
	// Upwards from the same anchor, keeping what is already selected.
	s = click(s, now, "e", { shift: true });
	assert.deepEqual(keys(s), ["a", "b", "d", "e"]);
});

test("shift+click with no anchor on screen just toggles that row", () => {
	let s = click(none, ["a", "b", "c"], "a", {});
	s = click(s, ["b", "c"], "c", { shift: true });
	assert.deepEqual(keys(s), ["a", "c"]);
	// The clicked row is the new anchor.
	s = click(s, ["b", "c"], "b", { shift: true });
	assert.deepEqual(keys(s), ["a", "b", "c"]);
});

test("select all takes every visible row, then clears them; hidden selected rows are kept", () => {
	let s = click(none, ["x"], "x", {});
	const filtered = ["a", "b"];
	assert.equal(tally(s, filtered), "none");
	s = selectAll(s, filtered);
	assert.deepEqual(keys(s), ["a", "b", "x"]);
	assert.equal(tally(s, filtered), "all");
	s = selectAll(s, filtered);
	assert.deepEqual(keys(s), ["x"]);
	s = click(s, filtered, "a", {});
	assert.equal(tally(s, filtered), "some");
	assert.equal(tally(s, []), "none");
});

test("rows that vanish leave the selection, and so does an anchor that vanished", () => {
	let s = click(none, ["a", "b", "c"], "a", {});
	s = click(s, ["a", "b", "c"], "c", {});
	s = prune(s, ["a", "b"]);
	assert.deepEqual(keys(s), ["a"]);
	assert.equal(s.anchor, null);
	// Nothing vanished: the same selection comes back, so nothing re-renders.
	assert.equal(prune(s, ["a", "b"]), s);
});

test("shift+arrow extends from the anchor and shrinks when it turns back", () => {
	const order = ["a", "b", "c", "d"];
	let r = extend(none, order, "b", 1);
	assert.deepEqual([keys(r.sel), r.focus], [["b", "c"], "c"]);
	r = extend(r.sel, order, r.focus, 1);
	assert.deepEqual([keys(r.sel), r.focus], [["b", "c", "d"], "d"]);
	r = extend(r.sel, order, r.focus, -1);
	r = extend(r.sel, order, r.focus, -1);
	r = extend(r.sel, order, r.focus, -1);
	assert.deepEqual([keys(r.sel), r.focus], [["a", "b"], "a"]);
	// At the edge it stays put.
	r = extend(r.sel, order, r.focus, -1);
	assert.deepEqual([keys(r.sel), r.focus], [["a", "b"], "a"]);
});
