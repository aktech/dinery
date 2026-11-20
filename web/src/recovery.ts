// Bringing back crashed agents and sandboxes: which ones, their checkpoints,
// and their files as one download.

import { ago } from "./changes-view.ts";
import type { AgentInfo, CheckpointInfo, Response } from "./types.ts";

/** It exited with an error and nobody stopped it: Recover brings it back. */
export function crashed(a: AgentInfo): boolean {
	return !a.stopped && a.status.state === "exited" && a.status.code !== 0;
}

export interface CheckpointRow {
	key: string;
	project: string;
	id: string;
	/** The branch it was on and how long ago it was taken. */
	label: string;
}

/** Newest first, each as its project and "branch, how long ago". */
export function checkpointRows(list: CheckpointInfo[], now = Date.now()): CheckpointRow[] {
	return [...list]
		.sort((a, b) => b.at_ms - a.at_ms)
		.map((c) => {
			const when = ago(c.at_ms / 1000, now / 1000);
			return { key: `${c.project}/${c.id}`, project: c.project, id: c.id, label: c.branch ? `${c.branch}, ${when}` : when };
		});
}

/** `<sandbox>-files-<day>.tar.gz`, with only characters a file name can hold. */
export function archiveName(sandbox: string, day = new Date()): string {
	return `${safeName(sandbox)}-files-${day.toISOString().slice(0, 10)}.tar.gz`;
}

/** The file a sandbox's failure log downloads as. */
export function failureLogName(sandbox: string, day = new Date()): string {
	return `${safeName(sandbox)}-failure-${day.toISOString().slice(0, 10)}.log`;
}

/** Only characters a file name can hold. */
export const safeName = (sandbox: string) => sandbox.replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^-+|-+$/g, "") || "sandbox";

/** The whole archive, asked for piece by piece from `offset` 0. */
export async function readArchive(ask: (offset: number) => Promise<Response>): Promise<Uint8Array<ArrayBuffer>> {
	const parts: Uint8Array[] = [];
	let at = 0;
	for (;;) {
		const r = await ask(at);
		if (r.result !== "profile_blob") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
		const piece = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
		parts.push(piece);
		at += piece.length;
		if (at >= r.size || piece.length === 0) break;
	}
	const out = new Uint8Array(at);
	let o = 0;
	for (const p of parts) {
		out.set(p, o);
		o += p.length;
	}
	return out;
}
