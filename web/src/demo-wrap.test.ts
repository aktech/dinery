import { test } from "node:test";
import assert from "node:assert/strict";
import { wrapLine } from "./demo-wrap.ts";

test("a link broken across lines is closed before the break and opened again after the indent, so the indent is no link", () => {
	const open = "\x1b]8;;https://example.com/docs\x07";
	const out = wrapLine(`● see the ${open}billing docs here\x1b]8;;\x07 now`, 17, 2);
	assert.equal(out, `● see the ${open}billing\x1b]8;;\x07\r\n  ${open}docs here\x1b]8;;\x07 now`);
});

test("a word longer than a whole line starts a line of its own and is written whole, for the terminal to wrap, so an address stays one link", () => {
	assert.equal(wrapLine("● go https://example.com/a/very/long/path now", 22, 2), "● go\r\n  https://example.com/a/very/long/path now");
	assert.equal(wrapLine("● https://example.com/a/very/long/path now", 22, 2), "● https://example.com/a/very/long/path now");
});
