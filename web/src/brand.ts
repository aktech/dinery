// Which product's mark an agent wears. A Command agent is recognised by the
// program its line runs; anything unknown keeps the terminal glyph.

import type { Harness } from "./types";

export type Brand = "claude" | "openai" | "gemini" | "opencode" | "aider" | "pi" | "antigravity" | "cursor" | "amp" | "copilot" | "qwen" | "kimi" | "terminal";

/** dined's presets (crates/dine/src/presets.rs): id, the name shown until a
 * machine sends its own, the program it puts on PATH, and its mark. */
export const BUILT_IN: [id: string, name: string, program: string, brand: Brand][] = [
	["claude", "Claude Code", "claude", "claude"],
	["codex", "Codex", "codex", "openai"],
	["pi", "Pi", "pi", "pi"],
	["gemini", "Gemini CLI", "gemini", "gemini"],
	["opencode", "opencode", "opencode", "opencode"],
	["aider", "aider", "aider", "aider"],
	["antigravity", "Google Antigravity", "agy", "antigravity"],
	["cursor", "Cursor CLI", "cursor-agent", "cursor"],
	["amp", "Amp", "amp", "amp"],
	["copilot", "GitHub Copilot CLI", "copilot", "copilot"],
	["qwen", "Qwen Code", "qwen", "qwen"],
	["kimi", "Kimi Code", "kimi", "kimi"],
];
const IDS = new Map(BUILT_IN.map(([id, , , brand]) => [id, brand]));
const PROGRAMS = new Map(BUILT_IN.map(([, , program, brand]) => [program, brand]));

export function brandOf(h: Harness): Brand {
	if (h.kind === "claude") return "claude";
	if (h.kind === "codex") return "openai";
	if (h.kind === "preset") return IDS.get(h.id) ?? "terminal";
	// Skip `env` and `NAME=value` settings before the program, then drop its directory.
	const words = h.line.trim().split(/\s+/);
	const program = words.find((w, i) => !(i === 0 && w === "env") && !/^\w+=/.test(w)) ?? "";
	return PROGRAMS.get(program.split("/").pop()!) ?? "terminal";
}
