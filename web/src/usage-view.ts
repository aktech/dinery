// What a host's resource use says, in words and fractions, for the sidebar
// meter and the host page. The numbers come from dined (crates/dine/src/usage.rs).

import { size } from "./resize-view.ts";
import { pausedText } from "./model.ts";
import type { HostUsage, Resources, SandboxUsage, WorkspaceInfo } from "./types";

export type Tone = "ok" | "warm" | "hot";

/** Fractions past these turn a meter warm, then hot. */
const WARM = 0.75;
const HOT = 0.9;

export function tone(fraction: number): Tone {
	return fraction >= HOT ? "hot" : fraction >= WARM ? "warm" : "ok";
}

/** Cores with one decimal, without a trailing ".0". */
export function cores(milli: number): string {
	const tenths = Math.round(milli / 100);
	return tenths % 10 === 0 ? String(tenths / 10) : (tenths / 10).toFixed(1);
}

/** The memory dine may use in all: its cgroup cap, or the machine's. */
function room(u: HostUsage): number {
	return u.memory.cap_mib ?? u.memory.host_total_mib;
}

/** Cores in use: CPU time when two samples exist, else the 1 minute load. */
function busy(u: HostUsage): number {
	return u.cpu.used_milli ?? u.cpu.load_centi[0] * 10;
}

const loads = (u: HostUsage) => u.cpu.load_centi.map((l) => (l / 100).toFixed(2));

const frac = (n: number, of: number) => (of > 0 ? Math.min(n / of, 1) : 0);

/** The sidebar's glance at a host: bar fractions, a CPU percent and a tooltip with exact numbers. */
export function glance(u: HostUsage): { memory: number; cpu: number; label: string; tone: Tone; title: string } {
	const memory = frac(u.memory.used_mib, room(u));
	const cpu = frac(busy(u), u.cpu.cores * 1000);
	// What sandboxes hold against what they may: full means no new sandbox starts, whatever they use.
	const held = knowsReserved(u) ? frac(u.memory.reserved_mib, u.memory.limit_mib) : 0;
	const title = [...details(u), ...(pressureText(u) ? [pressureText(u)!] : [])].join("\n");
	return { memory, cpu, label: `${Math.round(cpu * 100)}%`, tone: hotter(tone(Math.max(memory, cpu, held)), pressureTone(u)), title };
}

/** A warning before and under memory pressure, as dined judges it; none with room to spare. */
function pressureText(u: HostUsage): string | undefined {
	switch (u.memory.pressure) {
		case "tight":
			return "Memory is getting tight: idle sandboxes give back their page cache now.";
		case "high":
			return "Under memory pressure: no sandbox starts until it eases, and idle sandboxes are paused (their work is saved first).";
		default:
			return undefined;
	}
}

const pressureTone = (u: HostUsage): Tone => (u.memory.pressure === "high" ? "hot" : u.memory.pressure === "tight" ? "warm" : "ok");

const RANK: Record<Tone, number> = { ok: 0, warm: 1, hot: 2 };
const hotter = (a: Tone, b: Tone): Tone => (RANK[b] > RANK[a] ? b : a);

/** One line each for memory, what is promised, CPU and disk. */
export function details(u: HostUsage): string[] {
	const m = u.memory;
	const of = m.cap_mib === null ? size(m.host_total_mib) : `${size(m.cap_mib)} (dine's cap; the machine has ${size(m.host_total_mib)})`;
	const over = m.committed_mib > room(u) ? overText(u) : "";
	const load = loads(u).join(" ");
	const second = knowsReserved(u) ? `Held by sandboxes: ${size(m.reserved_mib)} of ${size(m.limit_mib)} they may hold, ${size(m.sandboxes_used_mib)} in use` : `Promised to sandboxes: ${size(m.committed_mib)}${over}`;
	return [`Memory: ${size(m.used_mib)} used of ${of}`, second, `CPU: ${cores(busy(u))} of ${u.cpu.cores} cores, load ${load}`, `Disk: ${size(u.disk.free_mib)} free of ${size(u.disk.total_mib)}`];
}

const overText = (u: HostUsage) => (u.memory.cap_mib === null ? ", more than the machine has" : ", more than the cap");

export interface Card {
	key: "memory" | "cpu" | "disk";
	title: string;
	/** The headline number and what it is out of. */
	value: string;
	of: string;
	fraction: number;
	tone: Tone;
	lines: string[];
	/** What running sandboxes are promised, against the most allowed; `over` when it passes what there is. */
	promised?: { text: string; fraction: number; over: boolean };
	/** Where the headline's "out of" comes from, on hover. */
	hover?: string;
	/** Memory is short: what dine does about it. */
	warning?: string;
}

/** The machine says what each sandbox holds (newer machines): memory then reads as reserved, not promised. */
export const knowsReserved = (u: HostUsage) => u.sandboxes.some((s) => s.reserved);

/** "2 running, 1 paused": how many sandboxes are in each state, none left out. */
function census(u: HostUsage): string {
	const n = (pred: (s: HostUsage["sandboxes"][number]) => boolean) => u.sandboxes.filter(pred).length;
	const parts: [number, string][] = [
		[n((s) => s.state === "running"), "running"],
		[n((s) => s.state === "creating" || s.state === "restarting"), "starting"],
		[n((s) => s.state === "stopped" && !!s.paused), "paused"],
		[n((s) => s.state === "stopped" && !s.paused), "stopped"],
		[n((s) => s.state === "failed"), "failed"],
	];
	return parts
		.filter(([k]) => k > 0)
		.map(([k, w]) => `${k} ${w}`)
		.join(", ");
}

/** The memory card of a machine that says what sandboxes hold: reserved against what they may hold, and what they really use. */
function reservedCard(u: HostUsage): Card {
	const m = u.memory;
	const fraction = frac(m.reserved_mib, m.limit_mib);
	const of = m.cap_mib === null ? `the machine's ${size(m.host_total_mib)}` : `dine's cap of ${size(m.cap_mib)} (the machine has ${size(m.host_total_mib)})`;
	return {
		key: "memory",
		title: "Memory",
		value: size(m.reserved_mib),
		of: `reserved of ${size(m.limit_mib)} for sandboxes`,
		fraction,
		tone: hotter(tone(fraction), pressureTone(u)),
		warning: pressureText(u),
		lines: [`Sandboxes use ${size(m.sandboxes_used_mib)}; ${census(u)}`, `Machine: ${size(m.host_total_mib)}, ${size(m.host_available_mib)} free`],
		hover: `Sandboxes may hold ${size(m.limit_mib)}: ${of} less a reserve for dined and the host. A new sandbox starts only when its size fits in what is left.`,
	};
}

/** The host page's memory, CPU and disk cards. */
export function cards(u: HostUsage): Card[] {
	const m = u.memory;
	const memory = frac(m.used_mib, room(u));
	const cpu = frac(busy(u), u.cpu.cores * 1000);
	const used = Math.max(u.disk.total_mib - u.disk.free_mib, 0);
	const disk = frac(used, u.disk.total_mib);
	return [
		knowsReserved(u) ? reservedCard(u) : {
			key: "memory",
			title: "Memory",
			value: size(m.used_mib),
			of: m.cap_mib === null ? `of ${size(m.host_total_mib)}` : `of ${size(m.cap_mib)} cap`,
			fraction: memory,
			tone: tone(memory),
			lines: [`Machine: ${size(m.host_total_mib)}, ${size(m.host_available_mib)} free`],
			promised: { text: `Promised to running sandboxes: ${size(m.committed_mib)} of ${size(m.limit_mib)} allowed${m.committed_mib > room(u) ? overText(u) : ""}`, fraction: frac(m.committed_mib, m.limit_mib), over: m.committed_mib > room(u) },
		},
		{
			key: "cpu",
			title: "CPU",
			value: cores(busy(u)),
			of: `of ${u.cpu.cores} cores`,
			fraction: cpu,
			tone: tone(cpu),
			lines: [`Load ${loads(u).join(", ")}`],
			promised: { text: `Promised to running sandboxes: ${u.cpu.committed} CPUs of ${u.cpu.limit} allowed`, fraction: frac(u.cpu.committed, u.cpu.limit), over: u.cpu.committed > u.cpu.cores },
		},
		{
			key: "disk",
			title: "Disk",
			value: size(used),
			of: `used of ${size(u.disk.total_mib)}`,
			fraction: disk,
			tone: tone(disk),
			lines: [`${size(u.disk.free_mib)} free for sandboxes`, `Sandbox disks are sized ${size(u.disk.committed_mib)} in all; they only take what they write`],
		},
	];
}

export interface Meter {
	text: string;
	fraction: number;
	tone: Tone;
}

export interface SandboxRow {
	id: string;
	name: string;
	memory: Meter | null;
	cpu: Meter | null;
	/** Its configured size. */
	size: string;
	/** Why it has no meters. */
	note: string | null;
	/** What admission counts it as holding, on machines that say. */
	held?: string;
	/** Running, idle, paused (and why), on machines that say what it holds. */
	state?: string;
}

function meter(n: number, of: number, text: string): Meter {
	const fraction = frac(n, of);
	return { text, fraction, tone: tone(fraction) };
}

function sized(r: Resources): string {
	return [`${r.cpus} ${r.cpus === 1 ? "CPU" : "CPUs"}`, size(r.memory_mib), ...(r.disk_mib ? [`${size(r.disk_mib)} disk`] : [])].join(", ");
}

/** A sandbox as the agent list names it: its projects, or a sign-in's profile. */
function nameOf(id: string, w: WorkspaceInfo | undefined): string {
	if (w?.signin) return `Sign-in: ${w.signin}`;
	return w?.projects?.join(", ") || w?.name || id;
}

const STATE: Record<SandboxUsage["state"], string> = { running: "Running", creating: "Starting", restarting: "Restarting", stopped: "Stopped", failed: "Failed" };

/** One row per sandbox, named as the agent list names it. On a machine that says what each holds,
 * the heaviest held first, with its use against its limit and its state; else the machine's order (the busiest first). */
export function sandboxRows(u: HostUsage, workspaces: WorkspaceInfo[], now = Date.now()): SandboxRow[] {
	const reserved = knowsReserved(u);
	const list = reserved ? [...u.sandboxes].sort((a, b) => (b.reserved?.reserved_mib ?? 0) - (a.reserved?.reserved_mib ?? 0)) : u.sandboxes;
	return list.map((s) => {
		const w = workspaces.find((x) => x.id === s.workspace);
		const cpu = s.cpu_milli === null ? null : meter(s.cpu_milli, s.size.cpus * 1000, `${cores(s.cpu_milli)} of ${s.size.cpus} ${s.size.cpus === 1 ? "core" : "cores"}`);
		const row = { id: s.workspace, name: nameOf(s.workspace, w), cpu, size: sized(s.size) };
		const r = s.reserved;
		if (reserved && r) {
			const memory = r.used_mib === null ? null : meter(r.used_mib, r.limit_mib, `${size(r.used_mib)} of ${size(r.limit_mib)}`);
			const paused = s.paused ?? w?.paused;
			const state = s.state === "stopped" && paused ? pausedText(paused, now) : s.state === "running" && w?.pausable ? "Running, idle" : STATE[s.state];
			const note = memory || cpu || s.state !== "running" ? null : "Not measured yet";
			return { ...row, memory, note, held: r.reserved_mib > 0 ? `${size(r.reserved_mib)} reserved` : "Holds nothing", state };
		}
		const memory = s.memory_mib === null ? null : meter(s.memory_mib, s.size.memory_mib, `${size(s.memory_mib)} of ${size(s.size.memory_mib)}`);
		const note = memory || cpu ? null : s.state === "running" ? "Not measured yet" : s.state === "stopped" ? "Stopped" : s.state === "failed" ? "Failed" : "Starting";
		return { ...row, memory, note };
	});
}

/** The host page's watchdog panel: when it last looked, what it did, and what is wrong now. */
export function watchdogView(u: HostUsage, now: number): { title: string; lines: string[]; problems: string[] } | null {
	const w = u.watchdog;
	if (!w) return null;
	const secs = Math.max(0, Math.round((now - w.last_pass_ms) / 1000));
	const when = secs < 1 ? "just now" : secs < 120 ? `${secs} s ago` : `${Math.round(secs / 60)} min ago`;
	const n = (k: number, one: string, many: string) => `${k} ${k === 1 ? one : many}`;
	const did = [
		w.recoveries && n(w.recoveries, "agent started again", "agents started again"),
		w.stalls && n(w.stalls, "stall", "stalls"),
		w.oom_kills && n(w.oom_kills, "out-of-memory kill", "out-of-memory kills"),
		w.repairs && n(w.repairs, "repair", "repairs"),
	].filter(Boolean);
	return {
		title: "Watchdog",
		lines: [`Last check ${when}, ${w.passes} since dined started`, did.length ? did.join(", ") : "Nothing needed doing"],
		problems: w.problems,
	};
}
