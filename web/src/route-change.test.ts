import { test } from "node:test";
import assert from "node:assert/strict";
import { swipeCloses } from "./route-change.ts";

test("a drawer on the left closes on a swipe to the left of at least 50 px that is more sideways than up or down", () => {
	assert.equal(swipeCloses(-60, 10), true);
	assert.equal(swipeCloses(-49, 0), false, "too short: a tap that slid a little");
	assert.equal(swipeCloses(60, 0), false, "to the right opens, it does not close");
	assert.equal(swipeCloses(-60, 80), false, "mostly up or down: the drawer's list scrolls");
});
