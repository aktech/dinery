// The one copy of the published documents the app keeps: each online
// machine lists those its sandboxes published, fetched together and kept
// fresh while something shows them.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error.ts";
import { merged, type Kept } from "./artifacts-view.ts";
import type { Artifact } from "./types";
import { pollRuns } from "./poll.ts";

export interface ArtifactData {
	list: Kept[];
	error: string | null;
	loaded: boolean;
}

const EMPTY: ArtifactData = { list: [], error: null, loaded: false };

export class ArtifactStore {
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
			const poll = pollRuns(() => this.reload(), () => []);
			// A machine that comes online adds its documents.
			const unwatch = this.dine.subscribe(() => {
				const now = this.onlineIds();
				if (now !== this.online) void this.reload();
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
		const answers = await Promise.all(
			machines.map(async (s): Promise<[string, Artifact[]]> => {
				try {
					const r = await this.dine.request(s.machine, { op: "artifact_list" });
					if (r.result === "artifacts") return [s.machine.id, r.artifacts];
					if (r.result === "error") errors.push(inPlainWords(r.message, s.machine.name));
				} catch (e) {
					errors.push(inPlainWords(e instanceof Error ? e.message : String(e), s.machine.name));
				}
				return [s.machine.id, []];
			}),
		);
		this.data = { list: merged(answers), error: errors[0] ?? null, loaded: true };
		this.listeners.forEach((f) => f());
	}

	/** Deletes a document on the machine that keeps it. Throws in plain words. */
	async remove(k: Kept) {
		const m = this.dine.states.get(k.machine);
		if (!m || m.link !== "online") throw new Error("The machine that keeps it is not online.");
		const r = await this.dine.request(m.machine, { op: "artifact_delete", id: k.artifact.id });
		if (r.result === "error") throw new Error(inPlainWords(r.message, m.machine.name));
		await this.reload();
	}
}

const stores = new WeakMap<Dine, ArtifactStore>();
export function artifactStoreOf(dine: Dine): ArtifactStore {
	let s = stores.get(dine);
	if (!s) stores.set(dine, (s = new ArtifactStore(dine)));
	return s;
}

export function useArtifacts(dine: Dine): { data: ArtifactData; store: ArtifactStore } {
	const store = artifactStoreOf(dine);
	const [, tick] = useState(0);
	useEffect(() => store.subscribe(() => tick((n) => n + 1)), [store]);
	return { data: store.data, store };
}
