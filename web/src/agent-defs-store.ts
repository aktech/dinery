// The one copy of the workflow list the app keeps. Definitions sync
// across the fleet, so any online machine lists them; each definition's
// warnings come from the machine it is pinned to, which holds its credentials.

import { useEffect, useState } from "preact/hooks";
import type { Dine, MachineState } from "./dine";
import { inPlainWords } from "./machine-error.ts";
import { warningsByMachine } from "./agent-defs.ts";
import type { AgentDef, Request, Warning } from "./types";
import type { Run } from "./schedules-view.ts";
import { pollRuns } from "./poll.ts";

export interface DefData {
	defs: AgentDef[];
	warnings: Record<string, Warning[]>;
	runs: Run[];
	error: string | null;
	loaded: boolean;
}

const EMPTY: DefData = { defs: [], warnings: {}, runs: [], error: null, loaded: false };

export class DefStore {
	data = EMPTY;
	private listeners = new Set<() => void>();
	private stopPoll: (() => void) | undefined;
	private unwatch: (() => void) | undefined;
	private dine: Dine;
	constructor(dine: Dine) {
		this.dine = dine;
	}

	subscribe(f: () => void): () => void {
		this.listeners.add(f);
		if (this.listeners.size === 1) {
			this.stopPoll = pollRuns(() => this.reload(), () => this.data.runs);
			this.unwatch = this.dine.subscribe(() => {
				if (!this.data.loaded && this.online()) void this.reload();
			});
		}
		return () => {
			this.listeners.delete(f);
			if (this.listeners.size === 0) {
				this.stopPoll?.();
				this.unwatch?.();
			}
		};
	}

	online(): MachineState | undefined {
		return [...this.dine.states.values()].find((s) => s.link === "online");
	}

	private set(d: DefData) {
		this.data = d;
		this.listeners.forEach((f) => f());
	}

	async reload() {
		const m = this.online();
		if (!m) return;
		try {
			const r = await this.dine.request(m.machine, { op: "agent_def_list" });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "agent_defs") throw new Error(`unexpected reply ${r.result}`);
			const answers = new Map<string, Record<string, Warning[]>>([[m.machine.id, r.warnings]]);
			const others = [...this.dine.states.values()].filter((s) => s.link === "online" && s.machine.id !== m.machine.id);
			await Promise.all(
				others.map(async (s) => {
					const o = await this.dine.request(s.machine, { op: "agent_def_list" }).catch(() => null);
					if (o?.result === "agent_defs") answers.set(s.machine.id, o.warnings);
				}),
			);
			this.set({ defs: r.defs, warnings: warningsByMachine(r.defs, answers, m.machine.id), runs: r.runs, error: null, loaded: true });
		} catch (e) {
			this.set({ ...this.data, loaded: true, error: inPlainWords(e instanceof Error ? e.message : String(e), m.machine.name) });
		}
	}

	/**
	 * Sends a change to `to` (the machine whose credentials the editor
	 * listed, which decides whether a built-in has what it needs), else an
	 * online machine, then refreshes. Throws in plain words.
	 */
	async send(req: Request, to?: MachineState) {
		const m = to?.link === "online" ? to : this.online();
		if (!m) throw new Error("No machine is online to keep workflows.");
		const r = await this.dine.request(m.machine, req);
		if (r.result === "error") throw new Error(inPlainWords(r.message, m.machine.name));
		await this.reload();
	}
}

const stores = new WeakMap<Dine, DefStore>();
export function defStoreOf(dine: Dine): DefStore {
	let s = stores.get(dine);
	if (!s) stores.set(dine, (s = new DefStore(dine)));
	return s;
}

export function useAgentDefs(dine: Dine): { data: DefData; store: DefStore } {
	const store = defStoreOf(dine);
	const [, tick] = useState(0);
	useEffect(() => store.subscribe(() => tick((n) => n + 1)), [store]);
	return { data: store.data, store };
}

/** The machine a definition starts on: its pinned one, else `fallback` (the form's choice). */
export function startMachine(dine: Dine, def: AgentDef, fallback: string | null): MachineState | undefined {
	return dine.states.get(def.machine ?? fallback ?? "");
}
