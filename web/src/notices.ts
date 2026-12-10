// The warnings dine has about an agent (out of memory, finished work not
// pushed, a turn cut short, stalled), as one line each in the slim bar
// above its terminal: newest first, each dismissable until its finding
// changes. dine never types into an agent on its own: what it would say is
// offered here as a button its owner clicks.

import { size } from "./resize-view.ts";
import type { AgentInfo, AgentMessage, WorkspaceInfo } from "./types";

export type NoticeKind = "oom" | "unpushed" | "stalled" | "cut_short";

export interface Notice {
	kind: NoticeKind;
	/** Changes when the finding does, so a dismissal holds only for this one. */
	key: string;
	title: string;
	text: string;
	at: number;
	action?: "more_memory" | "ask_push" | "ask_continue" | "interrupt";
	/** What the action sends the agent, when it sends one of dine's words. */
	prompt?: string;
}

/** How long an out-of-memory kill is told of. */
const OOM_SHOWN_MS = 30 * 60_000;

export function agentNotices(agent: AgentInfo, workspace: WorkspaceInfo, now: number): Notice[] {
	if (agent.status.state === "exited") return [];
	const out: Notice[] = [];
	const oom = workspace.oom;
	if (oom && now - oom.at_ms <= OOM_SHOWN_MS) {
		const has = size(workspace.policy.memory_mib);
		const grown = oom.grown_to_mib ? ` dine already gave it more: ${size(oom.memory_mib)} became ${size(oom.grown_to_mib)}.` : ` It has ${has}. Give it more memory, or ask the agent to run fewer builds at once.`;
		out.push({
			kind: "oom",
			key: `oom:${oom.at_ms}`,
			title: "Out of memory",
			text: `The sandbox ran out of memory, so Linux stopped ${oom.process} (a program the agent ran).${grown}`,
			at: oom.at_ms,
			action: "more_memory",
		});
	}
	if (agent.unpushed) {
		const at = agent.unpushed_at ?? 0;
		out.push({
			kind: "unpushed",
			key: `unpushed:${at}:${agent.unpushed}`,
			title: "Not pushed",
			text: agent.unpushed.charAt(0).toUpperCase() + agent.unpushed.slice(1),
			at,
			action: "ask_push",
		});
	}
	const cut = agent.cut_short;
	if (cut && (agent.status.state === "idle" || agent.status.state === "needs_input")) {
		out.push({
			kind: "cut_short",
			key: `cut_short:${cut.at_ms}`,
			title: "Cut short",
			text: `${cut.why.charAt(0).toUpperCase() + cut.why.slice(1)}. It waits for you; dine sends nothing on its own.`,
			at: cut.at_ms,
			action: "ask_continue",
			prompt: cut.prompt,
		});
	}
	if (agent.stalled_since) {
		const why = agent.stalled_why ?? "no progress while it says it works";
		out.push({
			kind: "stalled",
			key: `stalled:${agent.stalled_since}`,
			title: "Stalled",
			text: `${why.charAt(0).toUpperCase() + why.slice(1)}. Interrupt sends Esc, as you would; dine types nothing on its own.`,
			at: agent.stalled_since,
			action: "interrupt",
		});
	}
	return out.sort((a, b) => b.at - a.at);
}

/** The notices not dismissed. */
export function shown(list: Notice[], dismissed: Set<string>): Notice[] {
	return list.filter((n) => !dismissed.has(n.key));
}

/** What the collapsed bar adds after the newest notice, when there are more. */
export function summaryLine(list: Notice[]): string | null {
	return list.length > 1 ? `+${list.length - 1} more` : null;
}

/** How far an "Ask it to push" got, from its message (null: it could not be sent). */
export function askedLine(m: AgentMessage | null): string {
	if (!m) return "Could not send the request; try again.";
	if (m.read_ms) return "Asked: it is working on it.";
	if (m.delivered_ms) return "Asked: dine typed it in.";
	return "Asked: dine waits until the agent is ready, then types it in.";
}

const KEY = "dine.notices.dismissed";

/** Dismissed notice keys for an agent, kept in this browser. */
export function loadDismissed(agent: string): Set<string> {
	try {
		const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string[]>;
		return new Set(all[agent] ?? []);
	} catch {
		return new Set();
	}
}

/** Keeps `keys` for `agent`, dropping keys of findings that are gone. */
export function saveDismissed(agent: string, keys: Set<string>, current: Notice[]): void {
	try {
		const all = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string[]>;
		const live = new Set(current.map((n) => n.key));
		all[agent] = [...keys].filter((k) => live.has(k));
		localStorage.setItem(KEY, JSON.stringify(all));
	} catch {
		// Private windows and blocked storage: dismissals last for this page only.
	}
}
