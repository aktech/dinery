// Bulk stop and delete over the selected rows: which requests to send (one
// per sandbox for sandbox actions), which rows are skipped and why, running
// them a few at a time, and the one-line summary afterwards.

import type { Link } from "./dine";
import { choices, type Op } from "./lifecycle.ts";
import { title, type Row } from "./model.ts";
import { rowKey } from "./selection.ts";
import { isShell } from "./shells.ts";
import type { Role } from "./types";

export type BulkOp = Exclude<Op, "start" | "pause" | "remove_agent">;

/** One request to send, and the selected rows it covers. */
export interface Target {
	key: string;
	op: BulkOp;
	row: Row;
	rows: string[];
}

export interface Plan {
	targets: Target[];
	skipped: { row: Row; reason: string }[];
}

/** Who is signed in to a machine, as its `me` answer says. */
export interface Me {
	email: string | null;
	role: Role;
}

/** Why the signed-in person may not stop or delete the row's sandbox, or null. Unknown: the machine decides. */
export function may(r: Row, me: Me | undefined): string | null {
	if (!me || me.role === "owner") return null;
	if (me.role === "viewer") return "Viewers can look but not stop or delete.";
	return r.workspace.agents[0]?.started_by === me.email ? null : "It belongs to someone else.";
}

const NOT_OFFERED: Record<BulkOp, string> = { stop_agent: "The agent is not running.", stop: "The sandbox is not running.", remove: "It cannot be deleted now." };

/** The requests `op` needs for `selected`: sandbox actions once per sandbox. */
export function plan(selected: Row[], op: BulkOp, linkOf: (machine: string) => Link, allowed: (r: Row) => string | null): Plan {
	const targets = new Map<string, Target>();
	const skipped: Plan["skipped"] = [];
	for (const row of selected) {
		const key = op === "stop_agent" ? rowKey(row) : `${row.machine.id}/${row.workspace.id}`;
		const t = targets.get(key);
		if (t) {
			t.rows.push(rowKey(row));
			continue;
		}
		const c = choices(row, linkOf(row.machine.id)).find((x) => x.op === op);
		const reason = allowed(row) ?? (op === "stop_agent" && row.workspace.state !== "running" ? NOT_OFFERED.stop : !c ? NOT_OFFERED[op] : c.disabled);
		if (reason) skipped.push({ row, reason });
		else targets.set(key, { key, op, row, rows: [rowKey(row)] });
	}
	return { targets: [...targets.values()], skipped };
}

/** Runs `fn` over `items`, at most `limit` at once; results in item order. */
export async function runLimited<T, R>(items: readonly T[], limit: number, fn: (t: T) => Promise<R>): Promise<R[]> {
	const out: R[] = new Array(items.length);
	let next = 0;
	const worker = async () => {
		while (next < items.length) {
			const i = next++;
			out[i] = await fn(items[i]);
		}
	};
	await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
	return out;
}

export type Outcome = { target: Target; ok: true } | { target: Target; ok: false; error: string };

const DONE: Record<BulkOp, [string, string, string]> = { stop_agent: ["Stopped", "agent", "agents"], stop: ["Stopped", "sandbox", "sandboxes"], remove: ["Deleted", "sandbox", "sandboxes"] };

/** "Deleted 7, 1 failed: api: reason"; `keep` is the rows of failures, to stay selected for a retry. */
export function summary(op: BulkOp, results: Outcome[]): { text: string; tone: "ok" | "bad"; keep: string[] } {
	const failed = results.filter((r): r is Extract<Outcome, { ok: false }> => !r.ok);
	const ok = results.length - failed.length;
	const [verb, one, many] = DONE[op];
	if (!failed.length) return { text: `${verb} ${ok} ${ok === 1 ? one : many}`, tone: "ok", keep: [] };
	const why = `${failed.length} failed: ${title(failed[0].target.row)}: ${failed[0].error}`;
	return { text: ok ? `${verb} ${ok}, ${why}` : why, tone: "bad", keep: failed.flatMap((f) => f.target.rows) };
}

/** What each sandbox in a delete holds: its agents (shells left out), whether any works now, and how many agents and open shells were not selected. */
export function deleteBrief(targets: Target[], selected: ReadonlySet<string>) {
	return targets.map((t) => {
		const w = t.row.workspace;
		const agents = w.agents.filter((a) => !isShell(a.harness));
		return {
			target: t,
			name: title(t.row),
			machine: t.row.machine.name,
			working: w.state === "running" && agents.some((a) => a.status.state === "working"),
			agents: agents.length,
			unselected: agents.filter((a) => !selected.has(rowKey({ machine: t.row.machine, agent: a }))).length,
			/** Shells close with it whether picked or not; they are not agents. */
			shells: w.agents.filter((a) => isShell(a.harness) && a.status.state !== "exited" && !selected.has(rowKey({ machine: t.row.machine, agent: a }))).length,
		};
	});
}
