// The one copy of the phone calls the app keeps: each online machine lists
// those its sandboxes asked for, with its calling settings, fetched together
// and read every 3 s while a call waits for an answer or is live.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error.ts";
import { hasLive, mergedCalls, type KeptCall } from "./calls-view.ts";
import type { Call, CallLimits, CallSettings, MachineInfo } from "./types";
import type { Run } from "./schedules-view.ts";
import { pollRuns } from "./poll.ts";

export interface CallData {
	list: KeptCall[];
	/** Each online machine's calling settings, by machine id. */
	settings: Map<string, CallSettings>;
	error: string | null;
	loaded: boolean;
}

const EMPTY: CallData = { list: [], settings: new Map(), error: null, loaded: false };
/** pollRuns reads fast while one of these is going. */
const GOING = [{ status: "running" } as Run];

export class CallStore {
	data = EMPTY;
	private listeners = new Set<() => void>();
	private stop: (() => void) | undefined;
	private online = "";
	private dine: Dine;
	constructor(dine: Dine) {
		this.dine = dine;
	}

	subscribe(f: () => void): () => void {
		this.listeners.add(f);
		if (this.listeners.size === 1) {
			const poll = pollRuns(
				() => this.reload(),
				() => (hasLive(this.data.list) ? GOING : []),
			);
			const unwatch = this.dine.subscribe(() => {
				if (this.onlineIds() !== this.online) void this.reload();
			});
			this.stop = () => (poll(), unwatch());
		}
		return () => {
			this.listeners.delete(f);
			if (this.listeners.size === 0) this.stop?.();
		};
	}

	private onlineIds(): string {
		return [...this.dine.states.values()]
			.filter((s) => s.link === "online")
			.map((s) => s.machine.id)
			.sort()
			.join(" ");
	}

	async reload() {
		this.online = this.onlineIds();
		const machines = [...this.dine.states.values()].filter((s) => s.link === "online");
		if (!machines.length) return;
		const errors: string[] = [];
		const settings = new Map<string, CallSettings>();
		const answers = await Promise.all(
			machines.map(async (s): Promise<[string, Call[]]> => {
				try {
					const r = await this.dine.request(s.machine, { op: "call_list" });
					if (r.result === "calls") {
						if (r.settings) settings.set(s.machine.id, r.settings);
						return [s.machine.id, r.calls];
					}
					if (r.result === "error") errors.push(inPlainWords(r.message, s.machine.name));
				} catch (e) {
					errors.push(inPlainWords(e instanceof Error ? e.message : String(e), s.machine.name));
				}
				return [s.machine.id, []];
			}),
		);
		this.data = { list: mergedCalls(answers), settings, error: errors[0] ?? null, loaded: true };
		this.listeners.forEach((f) => f());
	}

	private machine(id: string): MachineInfo {
		const m = this.dine.states.get(id);
		if (!m || m.link !== "online") throw new Error("The machine that keeps this call is not online.");
		return m.machine;
	}

	/** Sends one request about calls to `machine`; throws in plain words. */
	async ask(machine: string, req: Parameters<Dine["request"]>[1]) {
		const m = this.machine(machine);
		const r = await this.dine.request(m, req);
		if (r.result === "error") throw new Error(inPlainWords(r.message, m.name));
		await this.reload();
		return r;
	}

	decide(k: KeptCall, approve: boolean) {
		return this.ask(k.machine, { op: "call_decide", id: k.call.id, approve });
	}

	hangUp(k: KeptCall) {
		return this.ask(k.machine, { op: "call_hang_up", id: k.call.id });
	}

	setLimits(machine: string, limits: CallLimits) {
		return this.ask(machine, { op: "call_limits_set", limits });
	}

	connect(machine: string, key: string) {
		return this.ask(machine, { op: "call_connect", key });
	}

	disconnect(machine: string) {
		return this.ask(machine, { op: "call_disconnect" });
	}
}

const stores = new WeakMap<Dine, CallStore>();
export function callStoreOf(dine: Dine): CallStore {
	let s = stores.get(dine);
	if (!s) stores.set(dine, (s = new CallStore(dine)));
	return s;
}

export function useCalls(dine: Dine): { data: CallData; store: CallStore } {
	const store = callStoreOf(dine);
	const [, tick] = useState(0);
	useEffect(() => store.subscribe(() => tick((n) => n + 1)), [store]);
	return { data: store.data, store };
}
