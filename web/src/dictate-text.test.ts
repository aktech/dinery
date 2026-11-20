import { test } from "node:test";
import assert from "node:assert/strict";
import { insertSaid } from "./dictate-text.ts";

test("dictated words fill an empty field", () => {
	assert.deepEqual(insertSaid("", 0, 0, "fix the login page"), { value: "fix the login page", cursor: 18 });
});

test("dictated words go after what is typed, a space between", () => {
	assert.deepEqual(insertSaid("Fix the tests.", 14, 14, "Then open a PR."), { value: "Fix the tests. Then open a PR.", cursor: 30 });
});

test("dictated words go in the middle at the cursor, spaced, and the cursor ends after them", () => {
	assert.deepEqual(insertSaid("Fix tests", 3, 3, "the flaky"), { value: "Fix the flaky tests", cursor: 13 });
});

test("a selection is kept: the words go after it and replace nothing", () => {
	assert.deepEqual(insertSaid("Fix the tests", 4, 7, "flaky"), { value: "Fix the flaky tests", cursor: 13 });
});

test("no extra space after a space or a new line, and none before punctuation", () => {
	assert.deepEqual(insertSaid("Steps:\n", 7, 7, "run it"), { value: "Steps:\nrun it", cursor: 13 });
	assert.deepEqual(insertSaid("Fix it .", 6, 6, "now"), { value: "Fix it now .", cursor: 10 });
	assert.deepEqual(insertSaid("Fix it.", 6, 6, "now"), { value: "Fix it now.", cursor: 10 });
});

test("nothing said changes nothing", () => {
	assert.deepEqual(insertSaid("Fix it", 3, 3, "  "), { value: "Fix it", cursor: 3 });
});

test("a cursor past the end puts the words at the end", () => {
	assert.deepEqual(insertSaid("Fix", 99, 99, "it"), { value: "Fix it", cursor: 6 });
});
