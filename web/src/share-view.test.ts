import { test } from "node:test";
import assert from "node:assert/strict";
import { EVERYONE, fromProfileShare, itemKey, itemOf, itemShared, others, placedLine, setAccess, shareChanges, shareLine, skillShared, toProfileShare } from "./share-view.ts";
import type { ProfileShare } from "./types.ts";

const users = { "alice@example.com": "owner", "bob@example.com": "member", "carol@example.com": "viewer" } as const;

test("one shares with everyone listed but oneself", () => {
	assert.deepEqual(others(users, "alice@example.com"), ["bob@example.com", "carol@example.com"]);
	assert.deepEqual(others(undefined, "alice@example.com"), []);
});

test("each person gets none, use or edit; everyone stands for all", () => {
	let w = setAccess([], "bob@example.com", "use");
	w = setAccess(w, "carol@example.com", "edit");
	assert.deepEqual(w, [
		{ who: "bob@example.com", edit: false },
		{ who: "carol@example.com", edit: true },
	]);
	assert.deepEqual(setAccess(w, "bob@example.com", "none"), [{ who: "carol@example.com", edit: true }]);
	assert.deepEqual(setAccess(w, EVERYONE, "use"), [
		{ who: "bob@example.com", edit: false },
		{ who: "carol@example.com", edit: true },
		{ who: EVERYONE, edit: false },
	]);
});

test("the line says who has it, in words", () => {
	assert.equal(shareLine([]), "Only you");
	assert.equal(shareLine([{ who: EVERYONE, edit: false }]), "Everyone");
	assert.equal(shareLine([{ who: "bob@example.com", edit: true }]), "bob@example.com");
	assert.equal(shareLine([{ who: "bob@example.com", edit: false }, { who: "carol@example.com", edit: false }]), "bob@example.com and 1 more");
});

test("a profile share has one access for everyone it names", () => {
	const s: ProfileShare = { owner: "owner", item: { kind: "skill", name: "deploy" }, with: ["bob@example.com", EVERYONE], edit: true };
	assert.deepEqual(fromProfileShare(s), [
		{ who: "bob@example.com", edit: true },
		{ who: EVERYONE, edit: true },
	]);
	assert.deepEqual(toProfileShare([{ who: "bob@example.com", edit: false }, { who: "carol@example.com", edit: true }]), { with: ["bob@example.com", "carol@example.com"], edit: true });
	assert.deepEqual(skillShared([s], "deploy"), fromProfileShare(s));
	assert.deepEqual(skillShared([s], "other"), []);
});

test("an item is picked by a key, and several are shared with one change each", () => {
	assert.equal(itemKey({ kind: "skill", name: "deploy" }), "skill:deploy");
	assert.deepEqual(itemOf("file:.claude/CLAUDE.md"), { kind: "file", path: ".claude/CLAUDE.md" });
	assert.deepEqual(itemOf(itemKey({ kind: "profile" })), { kind: "profile" });
	const v = [{ who: "bob@example.com", edit: false }];
	assert.deepEqual(shareChanges(["skill:deploy", "file:.claude/agents/r.md"], v), [
		{ change: "share", item: { kind: "skill", name: "deploy" }, with: ["bob@example.com"], edit: false },
		{ change: "share", item: { kind: "file", path: ".claude/agents/r.md" }, with: ["bob@example.com"], edit: false },
	]);
	assert.deepEqual(shareChanges(["skill:deploy"], []), [{ change: "unshare", item: { kind: "skill", name: "deploy" } }]);
});

test("who has one file", () => {
	const s: ProfileShare = { owner: "owner", item: { kind: "file", path: ".claude/CLAUDE.md" }, with: ["*"], edit: false };
	assert.deepEqual(itemShared([s], { kind: "file", path: ".claude/CLAUDE.md" }), [{ who: "*", edit: false }]);
	assert.deepEqual(itemShared([s], { kind: "file", path: ".codex/AGENTS.md" }), []);
});

test("where a shared file went in your sandboxes, in words", () => {
	assert.equal(placedLine(".claude/agents/r.md", ".claude/agents/r.md"), null);
	assert.equal(placedLine(".claude/agents/r.md", ".claude/agents/r-from-alice.md"), "As ~/.claude/agents/r-from-alice.md: you have your own r.md");
	assert.equal(placedLine(".claude/CLAUDE.md", null), "Not in your sandboxes: you have your own ~/.claude/CLAUDE.md");
});
