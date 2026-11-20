import { test } from "node:test";
import assert from "node:assert/strict";
import { filterOptions, groupOptions, moveTo, typeahead, placement, type Option } from "./combobox-view.ts";

const opt = (value: string, label: string, detail?: string, group?: string): Option => ({ value, label, detail, group });

test("search matches the label or the secondary line, ignoring case", () => {
	const list = [opt("a", "dine", "Fix the login page"), opt("b", "api", "Write docs"), opt("c", "web", "LOGIN flow tests")];
	assert.deepEqual(filterOptions(list, "login").map((o) => o.value), ["a", "c"]);
	assert.deepEqual(filterOptions(list, "API").map((o) => o.value), ["b"]);
});

test("every word of the search must match, in any order and field", () => {
	const list = [opt("a", "dine", "machine-b"), opt("b", "dine", "machine-c"), opt("c", "api", "machine-b")];
	assert.deepEqual(filterOptions(list, "machine-b dine").map((o) => o.value), ["a"]);
});

test("a word may match loosely, as letters in order", () => {
	const list = [opt("a", "schedules-store"), opt("b", "settings")];
	assert.deepEqual(filterOptions(list, "schstr").map((o) => o.value), ["a"]);
});

test("closer matches come first: label start, then label, then the second line, then loose", () => {
	const list = [opt("loose", "w-e-b-x"), opt("detail", "api", "the web app"), opt("inside", "my-web"), opt("start", "website")];
	assert.deepEqual(filterOptions(list, "web").map((o) => o.value), ["start", "inside", "detail", "loose"]);
});

test("options gather under their group heading, groups in the order they first appear", () => {
	const list = [opt("1", "a", "", "machine-b"), opt("2", "b", "", "machine-c"), opt("3", "c", "", "machine-b"), opt("4", "d")];
	assert.deepEqual(
		groupOptions(list).map((g) => [g.group, g.options.map((o) => o.value)]),
		[["machine-b", ["1", "3"]], ["machine-c", ["2"]], ["", ["4"]]],
	);
});

test("arrows step over disabled options and wrap; Home and End go to the first and last that can be picked", () => {
	const list = [{ ...opt("a", "a"), disabled: true }, opt("b", "b"), opt("c", "c"), { ...opt("d", "d"), disabled: true }];
	assert.equal(moveTo(list, -1, "ArrowDown"), 1);
	assert.equal(moveTo(list, 1, "ArrowDown"), 2);
	assert.equal(moveTo(list, 2, "ArrowDown"), 1);
	assert.equal(moveTo(list, 1, "ArrowUp"), 2);
	assert.equal(moveTo(list, -1, "ArrowUp"), 2);
	assert.equal(moveTo(list, 2, "Home"), 1);
	assert.equal(moveTo(list, 1, "End"), 2);
	assert.equal(moveTo([], -1, "ArrowDown"), -1);
	assert.equal(moveTo([{ ...opt("x", "x"), disabled: true }], -1, "End"), -1);
});

test("typing in a short list jumps to the next label starting with the letters typed", () => {
	const list = [opt("o", "Owner"), opt("m", "Member"), opt("v", "Viewer"), opt("m2", "Maintainer")];
	assert.equal(typeahead(list, 0, "m"), 1);
	assert.equal(typeahead(list, 1, "m"), 3, "the same letter again moves on to the next match");
	assert.equal(typeahead(list, 3, "m"), 1, "and wraps");
	assert.equal(typeahead(list, 3, "ma"), 3, "more letters keep the current match when it still fits");
	assert.equal(typeahead(list, 0, "x"), 0, "no match keeps the highlight");
});

test("the list opens below its button, and above when only above has room for it", () => {
	assert.deepEqual(placement({ top: 100, bottom: 144 }, 800, 300), { above: false, maxHeight: 300 });
	assert.deepEqual(placement({ top: 600, bottom: 644 }, 800, 300), { above: true, maxHeight: 300 });
	// Neither side fits it whole: the roomier side, scrolling.
	assert.deepEqual(placement({ top: 300, bottom: 344 }, 500, 400), { above: true, maxHeight: 288 });
	assert.deepEqual(placement({ top: 150, bottom: 194 }, 500, 400), { above: false, maxHeight: 294 });
});

test("a workspace's short id finds it", () => {
	const list = [{ ...opt("a", "dine"), tag: "3f9a2c" }, { ...opt("b", "dine"), tag: "8b0d4e" }];
	assert.deepEqual(filterOptions(list, "8b0d").map((o) => o.value), ["b"]);
});

test("a group's heading finds its options", () => {
	const list = [opt("a", "dine", "", "machine-b"), opt("b", "dine", "", "machine-c")];
	assert.deepEqual(filterOptions(list, "machine-c").map((o) => o.value), ["b"]);
});
