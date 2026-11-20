import { test } from "node:test";
import assert from "node:assert/strict";
import { messageOf } from "./composer-text.ts";

test("a draft of nothing but spaces and blank lines sends nothing", () => {
	assert.equal(messageOf(""), null);
	assert.equal(messageOf("   \n\n\t "), null);
});

test("a draft is sent trimmed at its ends, its lines kept", () => {
	assert.equal(messageOf("  run it on staging \n"), "run it on staging");
	assert.equal(messageOf("\nfirst line\n\nsecond line  \n"), "first line\n\nsecond line");
});
