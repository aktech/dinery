// How the profile screen groups the profile's files.

import type { Plugins } from "./types";

export interface Instruction {
	path: string;
	agent: string;
	/** Bytes, or null when the profile does not set it. */
	size: number | null;
}

export interface Skill {
	name: string;
	agent: string;
	/** The folder, ending in "/", that holds the skill's files. */
	root: string;
	files: string[];
}

const INSTRUCTIONS: [string, string][] = [
	[".claude/CLAUDE.md", "Claude Code"],
	[".codex/AGENTS.md", "Codex"],
	[".gemini/GEMINI.md", "Gemini CLI"],
	[".config/opencode/AGENTS.md", "opencode"],
];

/** Claude Code's auto memory for one repository. */
export interface Memory {
	/** The folder under ~/.claude/projects/, from the repository's path. */
	key: string;
	/** The repository name for /workspace/<repo>, or the folder name. */
	repo: string;
	files: string[];
	/** Bytes, all files together. */
	size: number;
}

const MEMORY = /^\.claude\/projects\/([^/]+)\/memory\/[^/]+$/;

const SKILL_TREES: [string, string][] = [
	[".claude/skills/", "Claude Code"],
	[".codex/skills/", "Codex"],
];

export function groupFiles(files: Record<string, { size: number }>) {
	const instructions: Instruction[] = INSTRUCTIONS.map(([path, agent]) => ({ path, agent, size: path in files ? files[path].size : null }));
	const skills: Skill[] = [];
	const other: { path: string }[] = [];
	const memories: Memory[] = [];
		for (const path of Object.keys(files).sort()) {
		if (INSTRUCTIONS.some(([p]) => p === path) || path.startsWith(PLUGIN_FILES)) continue;
		const mem = MEMORY.exec(path);
		if (mem) {
			const key = mem[1];
			let m = memories.find((x) => x.key === key);
			if (!m) memories.push((m = { key, repo: key.startsWith("-workspace-") ? key.slice("-workspace-".length) : key, files: [], size: 0 }));
			m.files.push(path);
			m.size += files[path].size;
			continue;
		}
		const tree = SKILL_TREES.find(([t]) => path.startsWith(t));
		if (!tree) {
			other.push({ path });
			continue;
		}
		const name = path.slice(tree[0].length).split("/")[0];
		const root = `${tree[0]}${name}/`;
		let s = skills.find((x) => x.root === root);
		if (!s) skills.push((s = { name, agent: tree[1], root, files: [] }));
		s.files.push(path);
	}
	const order = (s: Skill) => SKILL_TREES.findIndex(([, a]) => a === s.agent);
	skills.sort((a, b) => order(a) - order(b) || a.name.localeCompare(b.name));
	memories.sort((a, b) => a.repo.localeCompare(b.repo));
	return { instructions, skills, other, memories };
}

/** Where Claude Code plugin files sit; the plugins list shows them. */
const PLUGIN_FILES = ".claude/plugins/";

export interface PluginRow {
	id: string;
	name: string;
	marketplace: string;
	version: string;
	/** The first 12 characters of the commit, or null. */
	commit: string | null;
	/** Where its marketplace comes from, e.g. "github example/plugins". */
	from: string;
	files: number;
	/** Bytes, all files together. */
	size: number;
}

export function listPlugins(plugins: Plugins | undefined, files: Record<string, { size: number }>): PluginRow[] {
	if (!plugins) return [];
	return Object.entries(plugins.plugins)
		.map(([id, p]) => {
			const [name, marketplace] = id.split("@");
			const root = `${PLUGIN_FILES}marketplaces/${marketplace}/${name}/`;
			const mine = Object.keys(files).filter((f) => f.startsWith(root));
			const s = plugins.marketplaces[marketplace]?.source ?? {};
			const at = ["repo", "url", "path", "package"].map((k) => s[k]).find((v) => typeof v === "string");
			const kind = typeof s.source === "string" ? s.source : "unknown";
			return {
				id,
				name,
				marketplace,
				version: p.version,
				commit: p.git_commit ? p.git_commit.slice(0, 12) : null,
				from: at ? `${kind} ${at}` : kind,
				files: mine.length,
				size: mine.reduce((n, f) => n + files[f].size, 0),
			};
		})
		.sort((a, b) => a.id.localeCompare(b.id));
}

/**
 * Whether the editor may open `path`, as an address names it: a file the profile has, or an
 * instruction file not written yet. Gives whose file it is, for the editor's words; null otherwise.
 */
export function editable(path: string, files: Record<string, unknown>): { agent: string } | null {
	const i = INSTRUCTIONS.find(([p]) => p === path);
	if (i) return { agent: i[1] };
	if (!(path in files)) return null;
	const m = groupFiles(files as Record<string, { size: number }>).memories.find((x) => x.files.includes(path));
	return { agent: m ? `Claude Code memory, ${m.repo}` : "" };
}
