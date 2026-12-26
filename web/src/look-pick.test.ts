import { test } from "node:test";
import assert from "node:assert/strict";
import { lookFrom, lookForKey } from "./look-pick.ts";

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
