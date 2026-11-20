import { test } from "node:test";
import assert from "node:assert/strict";
import { brandOf } from "./brand.ts";

const cmd = (line: string) => ({ kind: "command" as const, line });

test("the Claude and Codex harnesses show their makers' marks", () => {
	assert.equal(brandOf({ kind: "claude" }), "claude");
	assert.equal(brandOf({ kind: "codex" }), "openai");
});

test("a command is recognised by the program it runs", () => {
	assert.equal(brandOf(cmd("gemini")), "gemini");
	assert.equal(brandOf(cmd("opencode run 'fix it'")), "opencode");
	assert.equal(brandOf(cmd("aider --model sonnet")), "aider");
	assert.equal(brandOf(cmd("claude -p 'write tests'")), "claude");
	assert.equal(brandOf(cmd("codex exec 'lint'")), "openai");
});

test("a program named by its path or after environment settings is still recognised", () => {
	assert.equal(brandOf(cmd("/usr/local/bin/aider")), "aider");
	assert.equal(brandOf(cmd("  ~/.local/bin/gemini -p hi")), "gemini");
	assert.equal(brandOf(cmd("GEMINI_MODEL=pro gemini")), "gemini");
	assert.equal(brandOf(cmd("env FOO=1 BAR=2 opencode")), "opencode");
});

test("any other command keeps the terminal glyph", () => {
	assert.equal(brandOf(cmd("cargo test")), "terminal");
	assert.equal(brandOf(cmd("")), "terminal");
	assert.equal(brandOf(cmd("claudette")), "terminal");
	assert.equal(brandOf(cmd("echo claude")), "terminal");
	assert.equal(brandOf(cmd("FOO=claude")), "terminal");
	assert.equal(brandOf(cmd("constructor")), "terminal");
});

test("each preset agent wears its product's mark, also when run as a command", () => {
	const marks: [string, string, string][] = [
		["pi", "pi", "pi"],
		["gemini", "gemini", "gemini"],
		["opencode", "opencode", "opencode"],
		["aider", "aider", "aider"],
		["antigravity", "agy", "antigravity"],
		["cursor", "cursor-agent", "cursor"],
		["amp", "amp", "amp"],
		["copilot", "copilot", "copilot"],
		["qwen", "qwen", "qwen"],
		["kimi", "kimi", "kimi"],
	];
	for (const [id, program, brand] of marks) {
		assert.equal(brandOf({ kind: "preset", id }), brand, id);
		assert.equal(brandOf(cmd(`${program} --help`)), brand, program);
	}
	assert.equal(brandOf({ kind: "preset", id: "zed" }), "terminal");
});
