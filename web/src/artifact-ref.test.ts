import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { localRef } from "./artifact-ref.ts";

const { cases } = JSON.parse(readFileSync(new URL("./artifact-ref-cases.json", import.meta.url), "utf8")) as { cases: [string, string | null][] };

test("a reference names a file in the document's folder or nothing, as dine reads it", () => {
	for (const [raw, want] of cases) assert.equal(localRef(raw), want, JSON.stringify(raw));
});
