import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, userCode } from "./device-code.ts";

test("a code is read in any case, with or without its dash or spaces, as XXXX-XXXX", () => {
	assert.equal(userCode("WXYZ-2345"), "WXYZ-2345");
	assert.equal(userCode("wxyz2345"), "WXYZ-2345");
	assert.equal(userCode("  wxyz 2345 "), "WXYZ-2345");
	assert.equal(userCode("Wx-Yz-23-45"), "WXYZ-2345");
});

test("anything that is not eight letters and digits is no code", () => {
	assert.equal(userCode(""), null);
	assert.equal(userCode("WXYZ-234"), null);
	assert.equal(userCode("WXYZ-23456"), null);
	assert.equal(userCode("WXYZ-23!5"), null);
});

test("a span of seconds reads in the largest whole unit", () => {
	assert.equal(ago(0), "0 s");
	assert.equal(ago(42), "42 s");
	assert.equal(ago(60), "1 min");
	assert.equal(ago(299), "4 min");
	assert.equal(ago(3600), "1 h");
});
