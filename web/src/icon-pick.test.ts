import { test } from "node:test";
import assert from "node:assert/strict";
import { iconsFrom, iconsForKey } from "./icon-pick.ts";

test("the address picks an icon set, then this browser's choice, then the default", () => {
	assert.equal(iconsFrom("?demo=agents&icons=3", "5", 10, 1), 3);
	assert.equal(iconsFrom("?demo=agents", "5", 10, 1), 5);
	assert.equal(iconsFrom("?demo=agents", null, 10, 1), 1);
});

test("a set that does not exist is ignored", () => {
	assert.equal(iconsFrom("?icons=11", "4", 10, 1), 4);
	assert.equal(iconsFrom("?icons=0", null, 10, 2), 2);
	assert.equal(iconsFrom("?icons=x", "99", 10, 2), 2);
});

test("the keys 1 to 9 pick the first nine sets and 0 the tenth", () => {
	assert.equal(iconsForKey("1", 10), 1);
	assert.equal(iconsForKey("9", 10), 9);
	assert.equal(iconsForKey("0", 10), 10);
	assert.equal(iconsForKey("0", 9), null);
	assert.equal(iconsForKey("a", 10), null);
});
