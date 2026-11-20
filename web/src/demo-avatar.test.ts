import { test } from "node:test";
import assert from "node:assert/strict";
import { safeImage } from "./avatar.ts";
import { DEMO_FACE } from "./demo-avatar.ts";

test("the demo's profile picture is one the app accepts, so it shows instead of falling back to initials", () => {
	assert.equal(safeImage(DEMO_FACE), DEMO_FACE);
});
