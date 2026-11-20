import { test } from "node:test";
import assert from "node:assert/strict";
import { isJumpKey, mayTakeFocus } from "./terminal-focus.ts";

/** A focused element: its tag, and the containers it sits in (matched against the selector `closest` is asked about). */
const el = (tagName: string, within: string[] = [], isContentEditable = false) => ({
	tagName,
	isContentEditable,
	closest: (sel: string) => (within.some((w) => sel.split(",").some((s) => s.trim() === w)) ? {} : null),
});

test("the terminal may take the keyboard when nothing has it", () => {
	assert.equal(mayTakeFocus(null), true);
	assert.equal(mayTakeFocus(el("BODY")), true);
});

test("the terminal may take the keyboard from a button or a link the person pressed", () => {
	assert.equal(mayTakeFocus(el("BUTTON")), true);
	assert.equal(mayTakeFocus(el("A")), true);
});

test("the terminal keeps the keyboard it already has (xterm's own textarea)", () => {
	assert.equal(mayTakeFocus(el("TEXTAREA", [".term-host"])), true);
});

test("a field the person is typing in keeps the keyboard", () => {
	for (const tag of ["INPUT", "TEXTAREA", "SELECT"]) assert.equal(mayTakeFocus(el(tag)), false, tag);
	assert.equal(mayTakeFocus(el("DIV", [], true)), false, "contenteditable");
});

test("an open dialog, menu, popover or the command bar keeps the keyboard, even on a button inside it", () => {
	for (const box of ['[role="dialog"]', '[role="menu"]', '[role="listbox"]', "[popover]", "dialog", ".palette-wrap"]) assert.equal(mayTakeFocus(el("BUTTON", [box])), false, box);
});

const key = (o: Partial<{ key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }> = {}) => ({ key: "i", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...o });

test("I jumps back into the terminal from elsewhere on the page", () => {
	assert.equal(isJumpKey(key(), el("BODY")), true);
	assert.equal(isJumpKey(key(), el("BUTTON")), true);
});

test("I is a letter typed into the terminal or a field, not a jump", () => {
	assert.equal(isJumpKey(key(), el("TEXTAREA", [".term-host"])), false);
	assert.equal(isJumpKey(key(), el("INPUT")), false);
	assert.equal(isJumpKey(key(), el("BUTTON", ['[role="dialog"]'])), false);
});

test("only a plain I jumps: other keys and modifier combinations do not", () => {
	assert.equal(isJumpKey(key({ key: "j" }), el("BODY")), false);
	for (const m of ["ctrlKey", "metaKey", "shiftKey", "altKey"] as const) assert.equal(isJumpKey(key({ [m]: true }), el("BODY")), false, m);
});
