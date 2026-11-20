// The one copy of the schedules list the app keeps, and how it is fetched.

import type { Dine, MachineState } from "./dine";
import { inPlainWords } from "./machine-error.ts";
import type { Run, Schedule } from "./schedules-view.ts";
import { pollRuns } from "./poll.ts";
import { uploadFiles, type Attachment, type Outgoing } from "./files.ts";

export interface Data {
	schedules: Schedule[];
	runs: Run[];
	next: Record<string, number | null>;
	error: string | null;
	loaded: boolean;
}

export type Reach = "online" | "connecting" | "none";

const EMPTY: Data = { schedules: [], runs: [], next: {}, error: null, loaded: false };

/** One copy of the list per app, fetched from any online machine and kept fresh while something shows it. */
export class Store {
	data = EMPTY;
	private listeners = new Set<() => void>();
	private stopPoll: (() => void) | undefined;
	private unwatch: (() => void) | undefined;
	private loading = false;
	private lastReach: Reach | undefined;
	private dine: Dine;
	constructor(dine: Dine) {
		this.dine = dine;
	}

	subscribe(f: () => void): () => void {
		this.listeners.add(f);
		if (this.listeners.size === 1) {
			this.stopPoll = pollRuns(() => this.reload(), () => this.data.runs);
			// Machines come online after the app opens: load when the first one does.
			this.lastReach = this.reach();
			this.unwatch = this.dine.subscribe(() => this.machinesChanged());
		}
		return () => {
			this.listeners.delete(f);
			if (this.listeners.size === 0) {
				this.stopPoll?.();
				this.unwatch?.();
			}
		};
	}

	/** Whether a machine can be asked now, may soon be, or none can for the time being. */
	reach(): Reach {
		const links = [...this.dine.states.values()].map((s) => s.link);
		return links.includes("online") ? "online" : links.includes("connecting") ? "connecting" : "none";
	}

	private machinesChanged() {
		if (!this.data.loaded && !this.loading && this.online()) void this.reload();
		const r = this.reach();
		if (r !== this.lastReach) {
			this.lastReach = r;
			this.listeners.forEach((f) => f());
		}
	}

	online(): MachineState | undefined {
		return [...this.dine.states.values()].find((s) => s.link === "online");
	}

	private set(d: Data) {
		this.data = d;
		this.listeners.forEach((f) => f());
	}

	async reload() {
		const m = this.online();
		if (!m) return;
		this.loading = true;
		try {
			const r = await this.dine.request(m.machine, { op: "schedule_list" });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "schedules") throw new Error(`unexpected reply ${r.result}`);
			this.set({ schedules: r.schedules, runs: r.runs, next: r.next, error: null, loaded: true });
		} catch (e) {
			this.set({ ...this.data, loaded: true, error: inPlainWords(e instanceof Error ? e.message : String(e), m.machine.name) });
		} finally {
			this.loading = false;
		}
	}

	/** Sends files to the machine `send` talks to, so a schedule saved next can name them. */
	async upload(files: Outgoing[], progress: (done: number, total: number) => void): Promise<Attachment[]> {
		const m = this.online();
		if (!m) throw new Error("No machine is online to keep schedules.");
		return uploadFiles((r) => this.dine.request(m.machine, r), files, progress);
	}

	/** Sends a change to an online machine, then refreshes. Throws in plain words. */
	async send(req: Parameters<Dine["request"]>[1]) {
		const m = this.online();
		if (!m) throw new Error("No machine is online to keep schedules.");
		const r = await this.dine.request(m.machine, req);
		if (r.result === "error") throw new Error(inPlainWords(r.message, m.machine.name));
		await this.reload();
	}
}

const stores = new WeakMap<Dine, Store>();
export function storeOf(dine: Dine): Store {
	let s = stores.get(dine);
	if (!s) stores.set(dine, (s = new Store(dine)));
	return s;
}
