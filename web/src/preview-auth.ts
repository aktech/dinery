// Opening a preview's plain address, https://<port>-<sandbox>.<domain>/,
// in a browser where this app is signed in. The preview server sends a
// browser without its cookie here (/preview-auth?host=&path=); the app asks
// the machine running that sandbox for a one-time link to exactly that
// host, the same signed request a tap on the port makes, and sends the
// browser back to it. Only a host under a machine's own preview domain,
// naming a sandbox port this person sees served, is ever asked for.

import type { MachineInfo, PreviewPath, WorkspaceInfo } from "./types.ts";

export interface PreviewAsk {
	/** The preview's host, lowercase. */
	host: string;
	/** Where on that host to land: a path on it, else "/". */
	path: string;
}

/** What `findPreview` needs of the app's machines (`Dine`). */
export interface PreviewFleet {
	states: ReadonlyMap<string, PreviewSource>;
	/** The fleet's machines have been listed, so `states` has them all. */
	fleetKnown: boolean;
}

/** What `findPreview` needs of each machine (`MachineState`). */
export interface PreviewSource {
	machine: MachineInfo;
	synced: boolean;
	previews?: PreviewPath;
	workspaces: Pick<WorkspaceInfo, "id" | "ports">[];
	/** Why its last watch failed, if it did. */
	error?: string | null;
}

export type Found = { kind: "found"; machine: MachineInfo; workspace: string; port: number } | { kind: "wait"; on: string } | { kind: "refuse"; why: string };

const HOST = /^([1-9]\d{0,4})-([a-z0-9]+)\.((?:[a-z0-9-]+\.)+[a-z0-9-]+)$/;
/** The same rule as the preview server's `next_path`. */
const isPath = (p: string) => p.length <= 4096 && p.startsWith("/") && !p.startsWith("//") && !p.startsWith("/__dine/") && /^[\x21-\x7e]+$/.test(p) && !p.includes("\\");

/** The preview the address asks for, or null when it names no preview host. */
export function parsePreviewAsk(search: string): PreviewAsk | null {
	const q = new URLSearchParams(search);
	const host = (q.get("host") ?? "").toLowerCase();
	const m = HOST.exec(host);
	if (!m || Number(m[1]) > 65535) return null;
	const path = q.get("path") ?? "/";
	return { host, path: isPath(path) ? path : "/" };
}

/**
 * The machine and sandbox port `ask` names, if this person sees it served.
 * Each machine's own list of the sandboxes this person sees decides it:
 * the lists the agents list shows. Nothing is refused until the fleet's
 * machines are listed and each has listed its sandboxes.
 */
export function findPreview(ask: PreviewAsk, fleet: PreviewFleet): Found {
	const [, port, workspace, domain] = HOST.exec(ask.host)!;
	const all = [...fleet.states.values()];
	const ours = all.filter((s) => s.previews?.path === "domain" && s.previews.domain === domain);
	for (const s of ours) {
		const w = s.workspaces.find((w) => w.id === workspace);
		if (!w) continue;
		if (w.ports.includes(Number(port))) return { kind: "found", machine: s.machine, workspace, port: Number(port) };
		return { kind: "refuse", why: `Nothing is serving on port ${port} in sandbox ${workspace} now. Start the server, then open the address again.` };
	}
	if (!fleet.fleetKnown) return { kind: "wait", on: "the list of your fleet's machines" };
	const quiet = all.filter((s) => !s.synced);
	if (quiet.length) return { kind: "wait", on: quiet.map((s) => (s.error ? `${s.machine.name} (${s.error})` : s.machine.name)).join(", ") };
	const asked = `Machines asked: ${all.map((s) => `${s.machine.name}: ${whyNot(s, domain)}`).join("; ")}.`;
	if (ours.length === 0) return { kind: "refuse", why: `${ask.host} is not a preview address of your machines. ${asked}` };
	return { kind: "refuse", why: `Sandbox ${workspace} is not one of yours, or it is gone. ${asked} If it is someone else's, ask its owner to share it with you.` };
}

/** Why machine `s` does not hold the asked sandbox under `domain`. */
function whyNot(s: PreviewSource, domain: string): string {
	const p = s.previews;
	if (!p) return "too old to say where its previews open";
	if (p.path === "lan") return `its previews open on its home network, not at ${domain}`;
	if (p.path === "unavailable") return "it has no preview domain";
	if (p.domain !== domain) return `its previews are at ${p.domain}, not ${domain}`;
	const n = s.workspaces.length;
	return `not among the ${n} sandbox${n === 1 ? "" : "es"} it shows you`;
}

/** Where to send the browser: the machine's link for `ask`'s host, going on to `ask`'s path; null for a link anywhere else. */
export function backTo(link: string, ask: PreviewAsk): string | null {
	const expected = `https://${ask.host}/__dine/open?t=`;
	if (!link.startsWith(expected) || !/^[0-9a-f]+$/.test(link.slice(expected.length))) return null;
	return ask.path === "/" ? link : `${link}&next=${encodeURIComponent(ask.path)}`;
}

const WINDOW_MS = 60_000;
const MAX_TRIES = 3;

/** Remembers one more try for a host: a browser sent here a third time in a minute is not keeping the cookie, and is stopped. */
export function tooManyTries(prev: number[], now: number): { tries: number[]; stop: boolean } {
	const tries = [...prev.filter((t) => now - t < WINDOW_MS), now];
	return { tries, stop: tries.length >= MAX_TRIES };
}
