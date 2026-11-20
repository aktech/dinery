import { test } from "node:test";
import assert from "node:assert/strict";
import { tipPlacement } from "./full-text-view.ts";

const desk = { width: 1280, height: 860 };
const phone = { width: 390, height: 844 };

test("the tip opens under the text, lined up with its left edge", () => {
	const p = tipPlacement({ left: 200, top: 40, bottom: 56 }, desk);
	assert.equal(p.left, 200);
	assert.equal(p.top, 60);
	assert.equal(p.bottom, undefined);
	assert.equal(p.width, 480);
});

test("near the right edge it moves left to stay 16px inside the window", () => {
	const p = tipPlacement({ left: 1100, top: 40, bottom: 56 }, desk);
	assert.equal(p.left, 1280 - 16 - 480);
});

test("on a phone it is the window's width less a 16px gutter each side", () => {
	const p = tipPlacement({ left: 60, top: 40, bottom: 56 }, phone);
	assert.equal(p.width, 390 - 32);
	assert.equal(p.left, 16);
});

test("at the bottom of the window it opens above the text instead", () => {
	const p = tipPlacement({ left: 200, top: 800, bottom: 820 }, desk);
	assert.equal(p.top, undefined);
	assert.equal(p.bottom, 860 - 800 + 4);
	assert.ok(p.maxHeight <= 800 - 12);
});

test("its height is capped, so a long prompt scrolls inside it", () => {
	const p = tipPlacement({ left: 200, top: 40, bottom: 56 }, desk);
	assert.equal(p.maxHeight, 320);
	const short = tipPlacement({ left: 200, top: 40, bottom: 56 }, { width: 1280, height: 200 });
	assert.equal(short.maxHeight, 200 - 56 - 12);
});
