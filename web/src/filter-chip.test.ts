import { test } from "node:test";
import assert from "node:assert/strict";
import { chipSummary, menuLeft } from "./filter-chip-text.ts";

const machines = [
	{ value: "machine-b", label: "machine-b" },
	{ value: "rack", label: "rack" },
	{ value: "studio", label: "studio" },
];

test("a chip with nothing picked says it keeps everything", () => {
	assert.equal(chipSummary([], machines, "All"), "All");
});

test("a chip names one or two picks, in the menu's order", () => {
	assert.equal(chipSummary(["rack"], machines, "All"), "rack");
	assert.equal(chipSummary(["rack", "machine-b"], machines, "All"), "machine-b, rack");
});

test("three or more picks name the first and count the rest, so the chip stays short", () => {
	assert.equal(chipSummary(["studio", "rack", "machine-b"], machines, "All"), "machine-b +2");
});

test("a pick the menu no longer lists is not shown", () => {
	assert.equal(chipSummary(["gone"], machines, "All"), "All");
});

test("a chip's menu opens under it, and never closer than the page gutter to either edge", () => {
	assert.equal(menuLeft(120, 200, 1280), 120);
	// A chip near the right edge on a phone: pulled in to 16px from the edge.
	assert.equal(menuLeft(300, 200, 390), 390 - 200 - 16);
	// A chip at the left edge.
	assert.equal(menuLeft(4, 200, 390), 16);
});
