import { test } from "node:test";
import assert from "node:assert/strict";
import { keyboardUp, withCtrl } from "./term-keys.ts";

test("with Ctrl held from the key row, a typed letter goes as its control character, in either case", () => {
	assert.equal(withCtrl("c"), "\x03");
	assert.equal(withCtrl("C"), "\x03");
	assert.equal(withCtrl("a"), "\x01");
	assert.equal(withCtrl("z"), "\x1a");
});

test("Ctrl with the punctuation terminals give meaning to: space and @ are NUL, [ is Escape, ? is Delete", () => {
	assert.equal(withCtrl(" "), "\x00");
	assert.equal(withCtrl("@"), "\x00");
	assert.equal(withCtrl("["), "\x1b");
	assert.equal(withCtrl("\\"), "\x1c");
	assert.equal(withCtrl("]"), "\x1d");
	assert.equal(withCtrl("_"), "\x1f");
	assert.equal(withCtrl("?"), "\x7f");
});

test("Ctrl changes only the first key typed after it; anything with no control form goes as typed", () => {
	assert.equal(withCtrl("cd"), "\x03d");
	assert.equal(withCtrl("1"), "1");
	assert.equal(withCtrl("é"), "é");
	assert.equal(withCtrl("\x1b[A"), "\x1b[A");
	assert.equal(withCtrl(""), "");
});

test("a keyboard is up when what shows is shorter than the window by more than a bar's height", () => {
	// An iPhone 12: 844 tall, the keyboard 336.
	assert.equal(keyboardUp(508, 844), true);
	assert.equal(keyboardUp(844, 844), false);
	// Safari's toolbar collapsing or a zoom changes it a little: no keyboard.
	assert.equal(keyboardUp(800, 844), false);
});
