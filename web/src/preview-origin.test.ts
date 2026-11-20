import { test } from "node:test";
import assert from "node:assert/strict";
import { previewOrigin } from "./preview-origin.ts";

const hosted = new URL("https://dine.example.com/");
const local = new URL("http://127.0.0.1:7433/");

test("a configured https preview origin is used, without a trailing slash", () => {
	assert.equal(previewOrigin({ previewOrigin: "https://preview.example.net/" }, hosted), "https://preview.example.net");
});

test("plain http is accepted only for a loopback preview origin", () => {
	assert.equal(previewOrigin({ previewOrigin: "http://127.0.0.1:7434" }, local), "http://127.0.0.1:7434");
	assert.equal(previewOrigin({ previewOrigin: "http://localhost:7434" }, local), "http://localhost:7434");
	assert.equal(previewOrigin({ previewOrigin: "http://preview.example.net" }, hosted), "");
});

test("the app's own origin is never a preview origin", () => {
	assert.equal(previewOrigin({ previewOrigin: "https://dine.example.com" }, hosted), "");
});

test("without a usable config there is no preview origin, so previews use the LAN", () => {
	for (const c of [null, {}, { previewOrigin: 42 }, { previewOrigin: "not a url" }, { previewOrigin: "javascript:alert(1)" }]) {
		assert.equal(previewOrigin(c, hosted), "", JSON.stringify(c));
	}
});
