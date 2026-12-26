import { test } from "node:test";
import assert from "node:assert/strict";
import { lookFrom, lookForKey } from "./look-pick.ts";

test("the address picks a direction, then this browser's choice, then the first", () => {
	assert.equal(lookFrom("?demo=agents&look=3", "2", 3), 3);
	assert.equal(lookFrom("?demo=agents", "2", 3), 2);
	assert.equal(lookFrom("?demo=agents", null, 3), 1);
});

test("a direction that does not exist is ignored", () => {
	assert.equal(lookFrom("?look=4", "2", 3), 2);
	assert.equal(lookFrom("?look=0", null, 3), 1);
	assert.equal(lookFrom("?look=x", "9", 3), 1);
});

test("the keys 1 to 3 pick a direction and every other key is left alone", () => {
	assert.equal(lookForKey("1", 3), 1);
	assert.equal(lookForKey("3", 3), 3);
	assert.equal(lookForKey("4", 3), null);
	assert.equal(lookForKey("0", 3), null);
	assert.equal(lookForKey("a", 3), null);
});
