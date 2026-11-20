// The prose of a reply, and nothing else, read off each harness's working
// screen: Claude Code's as dine-guest captured it (its reply and working
// line put in, as that session was not signed in), Codex's and Gemini CLI's
// in their own status-line formats.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { SpeechFeed, progressOf, replyFromScreen } from "./voice-text.ts";

const screens: [string, string][] = [
	["claude-code", "Without using any tools or files, explain in three short paragraphs why the sky is blue, then list two related facts."],
	["codex", "what does the build script do"],
	["gemini", "what does the build script do"],
];
const PROSE = "It builds a release into dist/ and writes an install script next to it.\nThe script checks the download's SHA-256 before installing.";

for (const [name, sent] of screens) {
	const screen = readFileSync(new URL(`./fixtures/voice-screens/${name}.txt`, import.meta.url), "utf8");

	test(`${name}: only the agent's prose is read off the screen`, () => {
		assert.equal(replyFromScreen(screen, sent), PROSE);
	});

	test(`${name}: spinners, counters, footers, banners and the input box are never spoken`, () => {
		const chrome = screen
			.split("\n")
			.filter((l) => !PROSE.split("\n").some((p) => l.includes(p)))
			.join("\n");
		const f = new SpeechFeed();
		assert.deepEqual(f.push(replyFromScreen(chrome, sent), true), []);
		assert.deepEqual(f.push(replyFromScreen(chrome, "a message no longer on screen"), true), []);
		for (const line of screen.split("\n")) {
			const p = progressOf(line);
			assert.ok(p === null || !/reticulat|working|counting|brewed|thinking/i.test(p), `${line} -> ${p}`);
		}
	});
}
