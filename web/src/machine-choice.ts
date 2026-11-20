// Which machine a form starts an agent on before anyone picks one: the
// machine last picked on this browser while it is online, else the online
// machine with the most free memory, as the daemon's own "any machine" does.

import type { Link } from "./dine";
import type { HostUsage, MachineInfo } from "./types";
import { knowsReserved } from "./usage-view.ts";

export interface Candidate {
	machine: Pick<MachineInfo, "id" | "name">;
	link: Link;
	usage?: HostUsage | null;
}

/** Memory a new sandbox could use: what the machine has available, or what is left under dine's cap when that is less,
 * and no more than sandboxes may still hold where the machine says what they hold. Null before it reports. */
export function freeMemory(u: HostUsage | null | undefined): number | null {
	if (!u) return null;
	const m = u.memory;
	const free = m.cap_mib === null ? m.host_available_mib : Math.min(m.host_available_mib, Math.max(m.cap_mib - m.used_mib, 0));
	return knowsReserved(u) ? Math.min(free, Math.max(m.limit_mib - m.reserved_mib, 0)) : free;
}

/** `last` while it is online, else the online machine with the most free memory; null when none is online. */
export function defaultMachine(ms: Candidate[], last: string | null): string | null {
	const online = ms.filter((m) => m.link === "online");
	if (last && online.some((m) => m.machine.id === last)) return last;
	let best: Candidate | null = null;
	for (const m of online) if (!best || (freeMemory(m.usage) ?? -1) > (freeMemory(best.usage) ?? -1)) best = m;
	return best?.machine.id ?? null;
}

/** The machine a form shows: one picked by hand, else the default once held while its machine is online, else the default now. */
export function machineChoice(ms: Candidate[], o: { picked: string | null; held: string | null; last: string | null }): string | null {
	if (o.picked) return o.picked;
	if (o.held && ms.some((m) => m.machine.id === o.held && m.link === "online")) return o.held;
	return defaultMachine(ms, o.last);
}

/** Whether the default can hold: no machine is still connecting and, if any is online, one has reported its use. A machine too old to report never does. */
export function settled(ms: Candidate[]): boolean {
	const online = ms.filter((m) => m.link === "online");
	return !ms.some((m) => m.link === "connecting") && (online.length === 0 || online.some((m) => m.usage != null));
}

const names = (ms: Candidate[]) => {
	const n = ms.map((m) => m.machine.name);
	return n.length === 1 ? n[0] : `${n.slice(0, -1).join(", ")} and ${n[n.length - 1]}`;
};

/** Why no machine can be picked: none added, still connecting, or all offline. */
export function noMachineReason(ms: Candidate[]): string {
	if (ms.length === 0) return "No machine is added yet. Add one in Settings.";
	const connecting = ms.filter((m) => m.link === "connecting");
	if (connecting.length) return `Connecting to ${names(connecting)}.`;
	return `${names(ms)} ${ms.length === 1 ? "is" : "are"} offline.`;
}

const LAST = "dine.lastMachine";

/** The machine last picked by hand on this browser, or null. */
export function lastMachine(): string | null {
	try {
		return localStorage.getItem(LAST);
	} catch {
		return null;
	}
}

/** Keeps a machine picked by hand, to choose it next time. */
export function rememberMachine(id: string) {
	try {
		localStorage.setItem(LAST, id);
	} catch {}
}
