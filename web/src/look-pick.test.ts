import { test } from "node:test";
import assert from "node:assert/strict";
import { fromSet, lookFrom, lookForKey, toSet } from "./look-pick.ts";

test("the address picks a direction, then this browser's choice, then the default", () => {
	assert.equal(lookFrom("?demo=agents&look=3", "2", 4, 4), 3);
	assert.equal(lookFrom("?demo=agents", "2", 4, 4), 2);
	assert.equal(lookFrom("?demo=agents", null, 4, 4), 4);
	assert.equal(lookFrom("?demo=agents", null, 3), 1);
});

test("a direction that does not exist is ignored", () => {
	assert.equal(lookFrom("?look=5", "2", 4, 4), 2);
	assert.equal(lookFrom("?look=0", null, 4, 4), 4);
	assert.equal(lookFrom("?look=x", "9", 4, 4), 4);
});

test("the keys 1 to 4 pick a direction and every other key is left alone", () => {
	assert.equal(lookForKey("1", 4), 1);
	assert.equal(lookForKey("4", 4), 4);
	assert.equal(lookForKey("5", 4), null);
	assert.equal(lookForKey("0", 4), null);
	assert.equal(lookForKey("a", 4), null);
});

test("a choice kept from an older set of directions is ignored, so a redesign opens on its default once", () => {
	assert.equal(lookFrom("?demo=agents", fromSet("1", "b"), 4, 4), 4);
	assert.equal(lookFrom("?demo=agents", fromSet("a:2", "b"), 4, 4), 4);
	assert.equal(lookFrom("?demo=agents", fromSet(toSet(2, "b"), "b"), 4, 4), 2);
	assert.equal(lookFrom("?demo=agents", fromSet(toSet(4, "b"), "b"), 4, 4), 4);
	assert.equal(fromSet(null, "b"), null);
});
