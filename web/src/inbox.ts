// The bell: each machine keeps every person's notices; the app merges them.

import type { EventKind, InboxItem, Notice } from "./types";

export interface BellEntry {
	/** The machine that holds it, by id: marking it read goes there. */
	machine: string;
	notice: Notice;
	read: boolean;
}

/** Every machine's notices, newest first, each once per machine. */
export function merge(bells: { machine: string; items: InboxItem[] }[]): BellEntry[] {
	const seen = new Set<string>();
	const out: BellEntry[] = [];
	for (const b of bells)
		for (const i of b.items) {
			const key = `${b.machine}\n${i.notice.id}`;
			if (seen.has(key)) continue;
			seen.add(key);
			out.push({ machine: b.machine, notice: i.notice, read: i.read });
		}
	return out.sort((a, b) => b.notice.at_ms - a.notice.at_ms);
}

/** One line of the bell: an agent's message alone, or every notice of one platform kind. */
export interface BellRow {
	key: string;
	kind: EventKind;
	/** Newest first. */
	entries: BellEntry[];
}

/** The bell's lines, newest first. What dine noticed by itself is grouped by kind, so twenty finished agents are one line, not twenty. */
export function rows(list: BellEntry[]): BellRow[] {
	const out: BellRow[] = [];
	const byKind = new Map<EventKind, BellRow>();
	for (const e of list) {
		if (e.notice.kind === "message") {
			out.push({ key: `${e.machine}:${e.notice.id}`, kind: "message", entries: [e] });
			continue;
		}
		const row = byKind.get(e.notice.kind);
		if (row) row.entries.push(e);
		else {
			const r = { key: `kind:${e.notice.kind}`, kind: e.notice.kind, entries: [e] };
			byKind.set(e.notice.kind, r);
			out.push(r);
		}
	}
	return out;
}

/** The count on the bell: lines with anything unread. */
export function badge(r: BellRow[]): number {
	return r.filter((row) => row.entries.some((e) => !e.read)).length;
}

/** One line: what happened to what, as the machines word it. */
export function headline(kind: EventKind, t: string): string {
	switch (kind) {
		case "message":
			return t;
		case "needs_input":
			return `${t} needs your input`;
		case "finished":
		case "run_finished":
			return `${t} finished`;
		case "agent_failed":
		case "run_failed":
			return `${t} failed`;
		case "sandbox_failed":
			return `The sandbox of ${t} failed`;
		case "machine_offline":
			return `${t} is offline`;
		case "machine_back":
			return `${t} is back online`;
		case "memory_pressure":
			return `${t} is low on memory`;
		case "disk_low":
			return `${t} is low on disk`;
		case "github_needs_you":
			return `${t} needs you`;
		case "connection_expired":
			return `${t} needs reconnecting`;
		case "device_added":
			return `${t} was added to your fleet`;
	}
}

/** Agent messages in `after` that are unread and were not in `before`: what the desktop app pops up. Nothing on the first read (`before` null), which is where things stand, not news. */
export function fresh(before: BellEntry[] | null, after: BellEntry[]): BellEntry[] {
	if (!before) return [];
	const seen = new Set(before.map((e) => `${e.machine}\n${e.notice.id}`));
	return after.filter((e) => e.notice.kind === "message" && !e.read && !seen.has(`${e.machine}\n${e.notice.id}`));
}
