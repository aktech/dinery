import { test } from "node:test";
import assert from "node:assert/strict";
import { allTags, parseTags, tagHue, TAG_HUES, withTag } from "./cred-tags.ts";
import type { CredInfo } from "./types.ts";

const c = (name: string, tags?: string[]): CredInfo => ({ name, env: "X", hosts: [], tags });

test("tags typed by a person become the words the machine keeps", () => {
	assert.deepEqual(parseTags(" Work, finance  work,,side-project "), ["work", "finance", "side-project"]);
	assert.deepEqual(parseTags(""), []);
});

test("the tag filter lists every tag once and shows only the credentials with the one picked", () => {
	const creds = [c("a", ["work", "finance"]), c("b", ["personal"]), c("d")];
	assert.deepEqual(allTags(creds), ["finance", "personal", "work"]);
	assert.deepEqual(withTag(creds, "work").map((x) => x.name), ["a"]);
	assert.deepEqual(withTag(creds, null).map((x) => x.name), ["a", "b", "d"]);
});

test("a tag's colour comes from its name: the same tag is the same colour everywhere, and tags spread over the palette", () => {
	assert.equal(tagHue("work"), tagHue("work"));
	assert.ok(tagHue("work") >= 1 && tagHue("work") <= TAG_HUES);
	const used = new Set(["work", "personal", "finance", "ops", "home", "billing", "client-a", "client-b", "research", "infra", "mail", "docs", "ci", "prod", "staging", "dev"].map(tagHue));
	assert.ok(used.size >= 6, `${used.size} of ${TAG_HUES} colours for 16 tags`);
});
