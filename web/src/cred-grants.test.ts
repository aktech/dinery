import { test } from "node:test";
import assert from "node:assert/strict";
import { grantChanges, lendable } from "./cred-grants.ts";

test("switches set on a sandbox become one grant or revoke per credential that changed", () => {
	assert.deepEqual(grantChanges(["claude", "github"], new Set(["claude", "grafana"])), [
		{ change: "revoke", credential: "github" },
		{ change: "grant", credential: "grafana" },
	]);
	assert.deepEqual(grantChanges(["claude"], new Set(["claude"])), []);
});

test("a person's own credential goes only to a sandbox of a person; the fleet's go anywhere", () => {
	const fleets = { name: "claude", id: "claude" };
	const own = { name: "claude-work", id: "u-1a2b3c4d-claude-work" };
	assert.equal(lendable(fleets, undefined), true);
	assert.equal(lendable(own, undefined), false);
	assert.equal(lendable(own, "alice@example.com"), true);
	assert.equal(lendable({ name: "claude" }, undefined), true);
});
