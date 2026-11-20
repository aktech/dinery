// Each OS logo the app embeds is its vendor's file byte for byte: the data URI decodes to the file kept in os/, and
// that file's sha256 is the one SOURCES.md records.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { OS_ASSETS } from "./os-assets.ts";

const here = new URL(".", import.meta.url).pathname;
const sources = readFileSync(`${here}SOURCES.md`, "utf8");

test("every embedded OS logo is its vendor's file, unchanged and recorded in SOURCES.md", () => {
	assert.deepEqual(Object.keys(OS_ASSETS).sort(), ["arch", "debian", "fedora", "linux", "ubuntu"]);
	for (const [logo, a] of Object.entries(OS_ASSETS)) {
		const file = readFileSync(`${here}os/${a.file}`);
		const [head, b64] = a.uri.split(",");
		assert.equal(head, `data:${a.type};base64`, logo);
		assert.ok(Buffer.from(b64, "base64").equals(file), `${logo}: the data URI is os/${a.file} byte for byte`);
		const sha = createHash("sha256").update(file).digest("hex");
		assert.ok(sources.includes(`\`os/${a.file}\``) && sources.includes(sha), `${logo}: SOURCES.md records os/${a.file} with sha256 ${sha}`);
	}
});
