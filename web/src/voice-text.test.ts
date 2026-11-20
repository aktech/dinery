import { test } from "node:test";
import assert from "node:assert/strict";
import { NEVER_SPOKEN, SPIN_SCREENS } from "./voice-screens.fixture.ts";
import { SpeechFeed, choiceFor, progressOf, promptFromScreen, replyFromScreen, speakable, spokenPrompt } from "./voice-text.ts";

test("code blocks are not read out; the listener hears that they are on screen", () => {
	const s = speakable("I fixed the parser.\n\n```rust\nfn main() {}\n```\n\nTests pass.");
	assert.equal(s, "I fixed the parser. The code is on screen. Tests pass.");
});

test("Markdown marks, links and inline code read as plain words", () => {
	const s = speakable("## Done\n\n- Renamed **`parse_args`** in [the CLI](https://example.com/cli.rs)\n- Added *two* tests");
	assert.equal(s, "Done. Renamed parse_args in the CLI. Added two tests.");
});

test("a diff and a table are named, not read", () => {
	const s = speakable("Here is the change:\n\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-old\n+new\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nDone.");
	assert.equal(s, "Here is the change: The diff is on screen. The table is on screen. Done.");
});

test("a long reply is cut at a sentence, and the listener hears that the rest is on screen", () => {
	const long = Array.from({ length: 30 }, (_, i) => `Step ${i + 1} went fine and nothing else broke.`).join(" ");
	const s = speakable(long, 40);
	assert.ok(s.endsWith("The rest is on screen."), s);
	assert.ok(s.split(" ").length <= 45, s);
	assert.match(s, /^Step 1 went fine and nothing else broke\. Step 2/);
});

test("a reply with nothing to say aloud still says where to look", () => {
	assert.equal(speakable("```\nls\n```"), "The code is on screen.");
	assert.equal(speakable("   "), "");
});

const CLAUDE_SCREEN = `╭───────────────────────────────╮
│ ✻ Welcome to Claude Code!     │
╰───────────────────────────────╯

> what does the build script do

⏺ Read(scripts/package.sh)
  ⎿  Read 80 lines (ctrl+r to expand)

⏺ It builds a release into dist/ and writes
  an install script next to it.

╭───────────────────────────────╮
│ >                             │
╰───────────────────────────────╯
  ? for shortcuts`;

test("the reply on a screen is what follows the message, without tool calls, the input box or hints", () => {
	assert.equal(replyFromScreen(CLAUDE_SCREEN, "what does the build script do"), "It builds a release into dist/ and writes\nan install script next to it.");
});

test("a screen that no longer shows the message gives nothing to speak: what is there may be anything", () => {
	assert.equal(replyFromScreen("$ make\nok: 12 tests\n$ ", "run the tests"), "");
});

test("while the agent writes, each sentence is spoken once it is complete, and only once", () => {
	const f = new SpeechFeed();
	assert.deepEqual(f.push("I looked at the par", false), []);
	assert.deepEqual(f.push("I looked at the parser. It reads", false), ["I looked at the parser."]);
	assert.deepEqual(f.push("I looked at the parser. It reads flags.", false), []);
	assert.deepEqual(f.push("I looked at the parser. It reads flags.", true), ["It reads flags."]);
	assert.deepEqual(f.push("I looked at the parser. It reads flags.", true), []);
});

test("a redrawn screen or the final answer does not repeat what was said", () => {
	const f = new SpeechFeed();
	f.push("Fixed it. Tests pass. ", false);
	assert.deepEqual(f.push("**Fixed it.** Tests pass.\n\nPushed to main.", true), ["Pushed to main."]);
});

test("a long turn stops talking at the word budget and says the rest is on screen", () => {
	const f = new SpeechFeed(12);
	const said = f.push("One two three four five. Six seven eight nine ten. Eleven twelve thirteen fourteen. Fifteen.", true);
	assert.deepEqual(said, ["One two three four five.", "Six seven eight nine ten.", "The rest is on screen."]);
});

test("what the agent is doing is said in a few words", () => {
	assert.equal(progressOf("⏺ Read(scripts/package.sh)"), "Reading package.sh");
	assert.equal(progressOf("⏺ Bash(cargo test --locked -p dine)"), "Running cargo test");
	assert.equal(progressOf("● Update(src/main.rs)"), "Editing main.rs");
	assert.equal(progressOf("⏺ Grep(pattern: \"voice\")"), "Searching");
	assert.equal(progressOf("✻ Compiling… (12s · esc to interrupt)"), null, "a spinner is never progress");
	assert.equal(progressOf("plain output line"), null);
});

const CLAUDE_ASK = `⏺ Bash(rm -rf dist)

╭──────────────────────────────────────────╮
│ Bash command                             │
│                                          │
│   rm -rf dist                            │
│                                          │
│ Do you want to proceed?                  │
│ ❯ 1. Yes                                 │
│   2. Yes, and don't ask again for rm     │
│   3. No, and tell Claude what to do      │
╰──────────────────────────────────────────╯`;

test("a Claude Code permission menu gives its question and numbered options", () => {
	assert.deepEqual(promptFromScreen(CLAUDE_ASK), {
		question: "Do you want to proceed?",
		options: [
			{ key: "1", label: "Yes" },
			{ key: "2", label: "Yes, and don't ask again for rm" },
			{ key: "3", label: "No, and tell Claude what to do" },
		],
	});
});

test("Codex and Gemini menus give the question above them, without key hints in the labels", () => {
	const codex = "Allow command?\n\n  $ rm -rf dist\n\n› 1. Allow (y)\n  2. Allow always (a)\n  3. Deny (esc)\n\n  Press enter to confirm";
	assert.deepEqual(promptFromScreen(codex), {
		question: "Allow command?",
		options: [
			{ key: "1", label: "Allow" },
			{ key: "2", label: "Allow always" },
			{ key: "3", label: "Deny" },
		],
	});
	const gemini = "│ Allow execution of: 'rm'?    │\n│                              │\n│ ● 1. Yes, allow once         │\n│   2. Yes, allow always       │\n│   3. No (esc)                │";
	assert.deepEqual(promptFromScreen(gemini)?.options.map((o) => o.label), ["Yes, allow once", "Yes, allow always", "No"]);
	assert.equal(promptFromScreen(gemini)?.question, "Allow execution of: 'rm'?");
});

test("a y/n prompt gives keys y and n, and a screen with no question gives null", () => {
	assert.deepEqual(promptFromScreen("Building...\nOverwrite config.toml? (y/n) "), {
		question: "Overwrite config.toml?",
		options: [
			{ key: "y", label: "Yes" },
			{ key: "n", label: "No" },
		],
	});
	assert.equal(promptFromScreen("Continue? [Y/n]")?.question, "Continue?");
	assert.equal(promptFromScreen("$ make\nok: 12 tests\n$ "), null);
});

test("a menu is spoken as its question and numbered choices", () => {
	const p = promptFromScreen(CLAUDE_ASK);
	assert.ok(p);
	assert.equal(spokenPrompt(p), "Do you want to proceed? Say one: Yes. Two: Yes, and don't ask again for rm. Three: No, and tell Claude what to do.");
	assert.equal(spokenPrompt({ question: "Overwrite config.toml?", options: [{ key: "y", label: "Yes" }, { key: "n", label: "No" }] }), "Overwrite config.toml? Say yes or no.");
});

test("what the owner says picks a choice by number, order, yes or no, or the label's words", () => {
	const menu = (promptFromScreen(CLAUDE_ASK) as NonNullable<ReturnType<typeof promptFromScreen>>).options;
	assert.equal(choiceFor("One.", menu), "1");
	assert.equal(choiceFor("option two", menu), "2");
	assert.equal(choiceFor("Option one.", menu), "1");
	assert.equal(choiceFor("the second one", menu), "2");
	assert.equal(choiceFor("Number 3", menu), "3");
	assert.equal(choiceFor("the first", menu), "1");
	assert.equal(choiceFor("The last one", menu), "3");
	assert.equal(choiceFor("Yes.", menu), "1");
	assert.equal(choiceFor("no", menu), "3");
	assert.equal(choiceFor("Yes, and don't ask again", menu), "2");
	assert.equal(choiceFor("option seven", menu), null);
	assert.equal(choiceFor("Use the dist folder instead", menu), null);
	const yn = [{ key: "y", label: "Yes" }, { key: "n", label: "No" }];
	assert.equal(choiceFor("yeah", yn), "y");
	assert.equal(choiceFor("Nope.", yn), "n");
	assert.equal(choiceFor("2", yn), "n");
});

for (const [harness, screen] of Object.entries(SPIN_SCREENS)) {
	test(`${harness}: only the agent's reply prose is read from a working screen`, () => {
		const reply = replyFromScreen(screen, "fix the flaky test");
		assert.equal(reply, "I'll look at the test first.");
		const said = new SpeechFeed().push(reply, true);
		assert.deepEqual(said, ["I'll look at the test first."]);
	});
	test(`${harness}: no line of a working screen is spoken as progress`, () => {
		for (const line of screen.split("\n")) {
			const p = progressOf(line);
			assert.ok(p === null || !NEVER_SPOKEN.test(p) || /^Running /.test(p), `${line} -> ${p}`);
			assert.doesNotMatch(p ?? "", /reticulating|crunching|working/i, line);
		}
	});
}
