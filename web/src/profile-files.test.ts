import { test } from "node:test";
import assert from "node:assert/strict";
/** What the machine lists: each file by size, its contents fetched apart. */
const sized = (o: Record<string, string>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, { size: new TextEncoder().encode(v).length }]));
import { groupFiles, listPlugins, editable } from "./profile-files.ts";

test("instruction files always show, set or not, in a fixed order", () => {
	const g = groupFiles(sized({ ".codex/AGENTS.md": "Be brief." }));
	assert.deepEqual(
		g.instructions.map((i) => [i.path, i.agent, i.size]),
		[
			[".claude/CLAUDE.md", "Claude Code", null],
			[".codex/AGENTS.md", "Codex", 9],
			[".gemini/GEMINI.md", "Gemini CLI", null],
			[".config/opencode/AGENTS.md", "opencode", null],
		],
	);
});

test("skills are grouped by folder, per agent, with their files", () => {
	const g = groupFiles(sized({
		".claude/skills/review/SKILL.md": "# Review",
		".claude/skills/review/scripts/check.sh": "echo ok",
		".codex/skills/review/SKILL.md": "# Review",
		".claude/skills/ship/SKILL.md": "# Ship",
	}));
	assert.deepEqual(
		g.skills.map((s) => [s.name, s.agent, s.files.length, s.root]),
		[
			["review", "Claude Code", 2, ".claude/skills/review/"],
			["ship", "Claude Code", 1, ".claude/skills/ship/"],
			["review", "Codex", 1, ".codex/skills/review/"],
		],
	);
	assert.equal(g.other.length, 0);
});

test("agents, commands and prompts are listed as other files", () => {
	const g = groupFiles(sized({ ".claude/commands/ship.md": "x", ".codex/prompts/fix.md": "y" }));
	assert.deepEqual(
		g.other.map((o) => o.path),
		[".claude/commands/ship.md", ".codex/prompts/fix.md"],
	);
});

test("Claude Code project memory is grouped per repository with file count and size", () => {
	const g = groupFiles(sized({
		".claude/projects/-workspace-dine/memory/MEMORY.md": "- a\n",
		".claude/projects/-workspace-dine/memory/user_role.md": "Owner.",
		".claude/projects/-workspace-Hello-World/memory/MEMORY.md": "- b",
		".claude/commands/ship.md": "x",
	}));
	assert.deepEqual(
		g.memories.map((m) => [m.repo, m.files, m.size]),
		[
			["dine", [".claude/projects/-workspace-dine/memory/MEMORY.md", ".claude/projects/-workspace-dine/memory/user_role.md"], 10],
			["Hello-World", [".claude/projects/-workspace-Hello-World/memory/MEMORY.md"], 3],
		],
	);
	assert.deepEqual(
		g.other.map((o) => o.path),
		[".claude/commands/ship.md"],
	);
});

test("Claude Code plugins are listed with version, source and files, and their files nowhere else", () => {
	const root = ".claude/plugins/marketplaces/fixmk/hello/";
	const files = { [`${root}skills/hello/SKILL.md`]: "Say hello.", [`${root}.claude-plugin/plugin.json`]: "{}", ".claude/commands/ship.md": "x" };
	const g = groupFiles(sized(files));
	assert.deepEqual(
		g.other.map((o) => o.path),
		[".claude/commands/ship.md"],
	);
	assert.equal(g.skills.length, 0);
	const plugins = {
		marketplaces: { fixmk: { source: { source: "github", repo: "example/fixmk" }, owner: null } },
		plugins: { "hello@fixmk": { version: "1.0.0", git_commit: "0123456789abcdef0123456789abcdef01234567", entry: { name: "hello" }, executables: [], installed_at: null } },
	};
	assert.deepEqual(listPlugins(plugins, sized(files)), [{ id: "hello@fixmk", name: "hello", marketplace: "fixmk", version: "1.0.0", commit: "0123456789ab", from: "github example/fixmk", files: 2, size: 12 }]);
	assert.deepEqual(listPlugins(undefined, sized(files)), []);
});

test("a memory folder from outside /workspace keeps its folder name", () => {
	const g = groupFiles(sized({ ".claude/projects/-home-alice-src-app/memory/MEMORY.md": "x" }));
	assert.equal(g.memories[0].repo, "-home-alice-src-app");
});

test("an instruction file shows its real size, whatever its contents", () => {
	const g = groupFiles({ ".claude/CLAUDE.md": { size: 31 * 1024 }, ".codex/AGENTS.md": { size: 2458 } });
	assert.deepEqual(g.instructions.filter((i) => i.size !== null).map((i) => [i.path, i.size]), [[".claude/CLAUDE.md", 31744], [".codex/AGENTS.md", 2458]]);
});

test("a file opened from its address is editable when the profile has it or it is an instruction file, and says whose it is", () => {
	const files = { ".claude/projects/-workspace-web/memory/MEMORY.md": { size: 3 }, ".claude/agents/x.md": { size: 1 } };
	assert.deepEqual(editable(".claude/CLAUDE.md", files), { agent: "Claude Code" });
	assert.deepEqual(editable(".claude/projects/-workspace-web/memory/MEMORY.md", files), { agent: "Claude Code memory, web" });
	assert.deepEqual(editable(".claude/agents/x.md", files), { agent: "" });
	assert.equal(editable(".ssh/authorized_keys", files), null);
});
