import assert from "node:assert/strict";
import { test } from "node:test";
import { onLan, previewNote } from "./ports.ts";

test("a machine with a preview domain: pages open at their own HTTPS address", () => {
	const n = previewNote("", "studio", { path: "domain", domain: "preview.example.net" });
	assert.ok(n?.includes("own HTTPS address"), n ?? "");
	assert.ok(n?.includes("preview.example.net"), n ?? "");
	assert.ok(!/network or tailnet|expired/.test(n ?? ""), n ?? "");
});

test("a machine on the home network, or one too old to say: the home network wording", () => {
	for (const path of [{ path: "lan" } as const, undefined]) {
		const n = previewNote("", "studio", path);
		assert.ok(n?.includes("studio's network or tailnet"), n ?? "");
		assert.ok(n?.includes("if a page says it expired, tap again"), n ?? "");
	}
});

test("a machine with neither says pages cannot open", () => {
	assert.match(previewNote("", "studio", { path: "unavailable" }) ?? "", /cannot open/);
});

test("with the app's own preview origin there is nothing to say", () => {
	assert.equal(previewNote("https://preview.example.net", "studio", { path: "lan" }), null);
});

test("only the home network path asks the device to join that network when a page fails", () => {
	assert.equal(onLan("", { path: "domain", domain: "preview.example.net" }), false);
	assert.equal(onLan("", { path: "lan" }), true);
	assert.equal(onLan("", undefined), true);
	assert.equal(onLan("https://preview.example.net", { path: "lan" }), false);
});
