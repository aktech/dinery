// What the resize dialog shows, worked out from the machine's plan: slider
// bounds and the marks on each track, preset sizes, the lines about the
// machine's room, and the line that says how a change applies.

import type { OomEvent, Resize, ResizePlan, Resources } from "./types";

export type Kind = "cpus" | "memory" | "disk";

/** A size in the app's words: "512 MB", "2 GB", "1.5 GB". */
export function size(mib: number): string {
	if (mib < 1024) return `${mib} MB`;
	// Exact for the steps the sliders take: 1.25, 1.5, 1.75 GB.
	if (mib % 256 === 0) return `${String(mib / 1024)} GB`;
	const tenths = Math.round((mib * 10) / 1024);
	return tenths % 10 === 0 ? `${tenths / 10} GB` : `${(tenths / 10).toFixed(1)} GB`;
}

/**
 * What to say when an agent exits 137 (killed, which in a sandbox means the
 * guest ran out of memory): a plain title and the next size up to offer.
 */
export function oomHint(code: number, memoryMib: number): { title: string; detail: string; suggestMib: number } | null {
	if (code !== 137) return null;
	const suggestMib = Math.max(4096, memoryMib * 2);
	return {
		title: "The agent ran out of memory in its sandbox",
		detail: `It has ${size(memoryMib)}. Try ${size(suggestMib)}.`,
		suggestMib,
	};
}

/** How long the agent page tells of an out-of-memory kill. */
const OOM_SHOWN_MS = 30 * 60_000;

/** What the agent page says of the sandbox's last out-of-memory kill, while it is recent. */
export function oomNotice(oom: OomEvent | undefined, memoryMib: number, now: number): { title: string; detail: string } | null {
	if (!oom || now - oom.at_ms > OOM_SHOWN_MS) return null;
	const mins = Math.floor((now - oom.at_ms) / 60_000);
	const when = mins < 1 ? "Just now." : mins === 1 ? "1 minute ago." : `${mins} minutes ago.`;
	const detail = oom.grown_to_mib
		? `${when} dine grew the sandbox from ${size(oom.memory_mib)} to ${size(oom.grown_to_mib)}.`
		: `${when} The sandbox has ${size(memoryMib)}. Give it more, or have the agent use less (fewer parallel build jobs).`;
	return { title: `The kernel killed ${oom.process} for running out of memory`, detail };
}

const STEP: Record<Kind, number> = { cpus: 1, memory: 256, disk: 1024 };

function pick(r: Resources, k: Kind): number | null {
	return k === "cpus" ? r.cpus : k === "memory" ? r.memory_mib : r.disk_mib;
}

/** A slider's bounds, in whole steps from its minimum; null for a disk with no size of its own. */
export function slider(p: ResizePlan, k: Kind): { min: number; max: number; step: number } | null {
	const min = pick(p.min, k);
	const max = pick(p.max, k);
	if (min === null || max === null) return null;
	const step = STEP[k];
	return { min, max: min + Math.max(0, Math.floor((max - min) / step)) * step, step };
}

/**
 * The marks on a slider's track, in its unit, or null when they fall off it:
 * the memory in use now, and the size past which a change restarts the
 * sandbox (it booted with no room beyond it).
 */
export function marks(p: ResizePlan, k: Kind, s: { min: number; max: number }): { used: number | null; restart: number | null } {
	const on = (v: number | null) => (v !== null && v >= s.min && v <= s.max ? v : null);
	const reach = k === "disk" || !p.live_max ? null : pick(p.live_max, k);
	return { used: k === "memory" ? on(p.memory_used_mib) : null, restart: reach !== null && reach < s.max ? Math.max(reach, s.min) : null };
}

const LADDER: Record<Kind, number[]> = { cpus: [1, 2, 4, 8, 16], memory: [2048, 4096, 8192, 16384, 32768], disk: [8192, 16384, 32768, 65536, 131072] };

/** The round sizes offered as chips: the ones the slider reaches. */
export function presets(k: Kind, s: { min: number; max: number }): number[] {
	return LADDER[k].filter((v) => v >= s.min && v <= s.max);
}

/** One short line under a size: what is in use and what the machine has free. */
export function note(k: Kind, p: ResizePlan, machine: string): string {
	const c = p.capacity;
	if (k === "cpus") return `${machine} has ${c.cpus} CPUs`;
	if (k === "disk") return `Grows only · ${size(c.disk_free_mib)} free on ${machine}`;
	const free = `${size(c.memory_free_mib)} free on ${machine}`;
	return p.memory_used_mib === null ? free : `${size(p.memory_used_mib)} in use · ${free}`;
}

/** The rest of the machine's room, behind the info button: what it can give, who holds it, where restarts begin. */
export function more(k: Kind, p: ResizePlan, machine: string): string[] {
	if (k === "disk") return [];
	const c = p.capacity;
	const show = (v: number) => (k === "cpus" ? String(v) : size(v));
	const out = [k === "cpus" ? `${machine} has ${c.cpus} CPUs and may promise up to ${c.cpus_limit} to its sandboxes.` : `${machine} has ${size(c.memory_mib)} and can back up to ${size(c.memory_limit_mib)} for its sandboxes.`];
	if (c.others) out.push(`${c.others === 1 ? "1 other sandbox holds" : `${c.others} other sandboxes hold`} ${show(k === "cpus" ? c.others_cpus : c.others_memory_mib)}.`);
	const reach = p.live_max ? pick(p.live_max, k) : null;
	if (reach !== null && reach < pick(p.max, k)!) out.push(`Past ${show(reach)} the sandbox restarts once; the agents resume.`);
	return out;
}

/** The sizes that moved, as a resize request; the rest stay null. */
export function changes(from: Resources, to: Resources): Resize {
	return {
		cpus: to.cpus !== from.cpus ? to.cpus : null,
		memory_mib: to.memory_mib !== from.memory_mib ? to.memory_mib : null,
		disk_mib: to.disk_mib !== from.disk_mib ? to.disk_mib : null,
	};
}

export type Tone = "none" | "live" | "restart" | "next" | "refused";

/** What Resize will do, in one line, and the button's label (null: nothing to apply). */
export function verdict(p: ResizePlan): { tone: Tone; text: string; action: string | null } {
	if (p.refused) return { tone: "refused", text: p.refused, action: null };
	switch (p.how) {
		case "live":
			return { tone: "live", text: "Applies live; the agents keep running.", action: "Resize" };
		case "restart":
			return { tone: "restart", text: "Restarts the sandbox once; the agents resume.", action: "Resize" };
		case "next_start":
			return { tone: "next", text: "Applies when the sandbox next starts.", action: "Save" };
		case "unchanged":
			return { tone: "none", text: "Pick a new size.", action: null };
	}
}
