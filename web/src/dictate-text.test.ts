import { test } from "node:test";
import assert from "node:assert/strict";
import { insertSaid, LiveWords, retype, tailAt } from "./dictate-text.ts";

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

test("retyping at a prompt erases only what changed, then types the rest", () => {
	assert.equal(retype("", "fix the"), "fix the");
	assert.equal(retype("fix the", "fix the parser"), " parser");
	assert.equal(retype("fix the barser", "fix the parser"), "\x7f\x7f\x7f\x7f\x7f\x7fparser");
	assert.equal(retype("fix it", ""), "\x7f".repeat(6));
	assert.equal(retype("same", "same"), "");
});

test("words shown as they are heard: each change once, what was shown before beside it, and a fresh start after the end", () => {
	const shown: [string, string][] = [];
	const live = new LiveWords((next, prev) => shown.push([next, prev]));
	live.heard("fix");
	live.heard("fix");
	live.heard("fix the");
	live.end("fix the parser");
	live.heard("run");
	live.end("");
	assert.deepEqual(shown, [
		["fix", ""],
		["fix the", "fix"],
		["fix the parser", "fix the"],
		["run", ""],
		["", "run"],
	]);
});

test("a new recording leaves the words of one that stopped on an error where they are", () => {
	const shown: [string, string][] = [];
	const live = new LiveWords((next, prev) => shown.push([next, prev]));
	live.heard("fix the");
	live.start();
	live.heard("run");
	assert.deepEqual(shown, [
		["fix the", ""],
		["run", ""],
	]);
});

test("the words that may still change are found just before where the dictated words end", () => {
	assert.deepEqual(tailAt("Please run the tests now", 20, "tests"), [15, 20]);
	assert.deepEqual(tailAt("run the tests", 13, "the tests"), [4, 13]);
	// Not there (the field changed, or nothing is unsure): nothing is marked.
	assert.equal(tailAt("run the tests", 13, "push"), null);
	assert.equal(tailAt("run the tests", 13, ""), null);
});
