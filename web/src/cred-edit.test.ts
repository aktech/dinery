import { test } from "node:test";
import assert from "node:assert/strict";
import { addTag, changes, shownName, suggestions } from "./cred-edit-logic.ts";
import type { CredInfo } from "./types";

const cred = (over: Partial<CredInfo> = {}): CredInfo => ({ name: "aws-111122223333", id: "aws-111122223333", env: "", hosts: [], ...over }) as CredInfo;

test("a name of its own shows first, with the account as the secondary line", () => {
	assert.deepEqual(shownName(cred({ label: "aws-personal" }), "AWS 111122223333"), { title: "aws-personal", sub: "AWS 111122223333" });
	assert.deepEqual(shownName(cred(), "AWS 111122223333"), { title: "AWS 111122223333", sub: null });
	assert.deepEqual(shownName(cred({ label: "  " }), "x"), { title: "x", sub: null });
});

test("suggestions are the fleet's other tags, prefix matches first", () => {
	const all = ["client", "dev", "personal", "prod", "studio-exp", "work"];
	assert.deepEqual(suggestions("p", ["work"], all), ["personal", "prod", "studio-exp"]);
	assert.deepEqual(suggestions("", ["work", "dev"], all), ["client", "personal", "prod", "studio-exp"]);
	assert.deepEqual(suggestions("x", [], all), ["studio-exp"]);
	assert.deepEqual(suggestions("WO", [], all), ["work"]);
});

test("a typed tag is added by the machine's rule", () => {
	assert.deepEqual(addTag(["work"], " Personal "), { tags: ["work", "personal"] });
	assert.deepEqual(addTag(["work"], "work"), { tags: ["work"] });
	assert.match(addTag([], "two words").error ?? "", /one word/);
	assert.match(addTag(Array.from({ length: 16 }, (_, i) => `t${i}`), "more").error ?? "", /at most 16/);
	assert.match(addTag([], "a".repeat(33)).error ?? "", /at most 32/);
});

test("only what changed is sent", () => {
	const c = cred({ label: "aws-personal", tags: ["work"] });
	assert.deepEqual(changes(c, "aws-personal", ["work"]), {});
	assert.deepEqual(changes(c, " ", ["work"]), { label: null });
	assert.deepEqual(changes(c, "aws-work", ["work", "prod"]), { label: "aws-work", tags: ["work", "prod"] });
	assert.deepEqual(changes(cred(), "", []), {});
});
