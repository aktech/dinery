// A sandbox's live CPU and memory: the last 15 minutes of readings, the
// memory limit it may reach before Linux kills a program, and the sparkline
// geometry the agent page draws them with. Readings come from the machine's
// `vitals` answer (history) and its usage stream (one every few seconds).

import { size } from "./resize-view.ts";
import { cores } from "./usage-view.ts";
import type { HostUsage, SandboxUsage, Vitals, VitalsEvent, WorkspaceInfo } from "./types";

/** How far back the graphs reach. */
export const WINDOW_MS = 15 * 60_000;

/** `history` then `live`, oldest first, one reading per instant (a later list's wins), none older than the window. */
export function merge(history: Vitals[], live: Vitals[], now: number): Vitals[] {
	const by = new Map<number, Vitals>();
	for (const s of [...history, ...live]) if (s.at_ms >= now - WINDOW_MS) by.set(s.at_ms, s);
	return [...by.values()].sort((a, b) => a.at_ms - b.at_ms);
}

/**
 * Past these fractions of its limit a sandbox's memory turns amber, then red. Linux kills a program only once
 * the guest has nothing left to reclaim, so 85% still leaves room to act (on an 8 GB sandbox about 1.2 GB, one
 * more compile or link); 95% means the next spike is a kill.
 */
const WARN = 0.85;
const DANGER = 0.95;

export type VitalsTone = "ok" | "warn" | "danger";

export function memoryTone(fraction: number): VitalsTone {
	return fraction >= DANGER ? "danger" : fraction >= WARN ? "warn" : "ok";
}

/** The memory a sandbox can use before a kill: the guest's size in the reading, else its configured size. */
export function limitOf(v: Vitals | null | undefined, policyMib: number): number {
	return v?.memory_limit_mib ?? policyMib;
}

/** "5.9 / 8 GB" and "5.9 GB": used to one decimal (so the width holds still), in the limit's unit. */
function memoryText(used: number, limit: number): { text: string; used: string } {
	if (limit < 1024) return { text: `${Math.round(used)} / ${limit} MB`, used: `${Math.round(used)} MB` };
	const n = (used / 1024).toFixed(1);
	return { text: `${n} / ${size(limit).replace(" GB", "")} GB`, used: `${n} GB` };
}

/** "1.4 cores", "1 core"; a sandbox barely ticking over reads "< 0.1 cores", not "0 cores". */
function cpuText(milli: number): string {
	const n = cores(milli);
	if (n === "0" && milli > 0) return "< 0.1 cores";
	return `${n} ${n === "1" ? "core" : "cores"}`;
}

export interface Reading {
	/** `used` alone, for where the limit does not fit (a phone's list, beside a bar that shows the fraction). */
	memory: { text: string; used: string; fraction: number; tone: VitalsTone } | null;
	cpu: { text: string } | null;
}

/** What a reading says in words: memory against its limit with a tone, CPU in cores. */
export function reading(v: Vitals | null | undefined, policyMib: number): Reading {
	const limit = limitOf(v, policyMib);
	const used = v?.memory_mib;
	const fraction = used === undefined || limit <= 0 ? 0 : Math.min(used / limit, 1);
	const c = v?.cpu_milli;
	return {
		memory: used === undefined ? null : { ...memoryText(used, limit), fraction, tone: memoryTone(fraction) },
		cpu: c === undefined ? null : { text: cpuText(c) },
	};
}

/** A sandbox's line in a usage event as a reading, stamped `now` (the event carries no time of its own). */
export function fromUsage(s: SandboxUsage, now: number): Vitals {
	return {
		at_ms: now,
		...(s.memory_mib !== null ? { memory_mib: s.memory_mib } : {}),
		...(s.cpu_milli !== null ? { cpu_milli: s.cpu_milli } : {}),
		...(s.memory_limit_mib !== undefined ? { memory_limit_mib: s.memory_limit_mib } : {}),
	};
}

/** A running sandbox's newest reading: from the usage stream when the machine sends it, else the one its listing carries. */
export function latest(u: Pick<HostUsage, "sandboxes"> | null | undefined, w: WorkspaceInfo, now: number): Vitals | null {
	if (w.state !== "running") return null;
	const s = u?.sandboxes.find((x) => x.workspace === w.id);
	return s ? fromUsage(s, now) : (w.vitals ?? null);
}

const r1 = (n: number) => Math.round(n * 10) / 10;

/** Where on a sparkline `at` falls: the window's start at 0, now at `width`. */
/** Where on a graph `at` falls: `from` at 0, `to` at `width`. */
const xOf = (at: number, from: number, to: number, width: number) => r1((width * (at - from)) / Math.max(to - from, 1));

export interface SparkBox {
	/** The time at the left edge, and at the right. */
	from: number;
	to: number;
	width: number;
	height: number;
	/** Readings further apart than this are not joined: the machine was not sending, or the sandbox was stopped. */
	gapMs: number;
}

type Pt = { x: number; y: number; top: number | null };

/**
 * A graph's SVG paths (memory, CPU, or the memory limit as it was): the line, the area under it to fill and, for summarized points, a band from the line up to
 * each point's highest (empty for raw readings). `max` is the top (the limit, or the cores); more is drawn at the top.
 */
export function spark(samples: Vitals[], kind: "memory" | "cpu" | "limit", max: number, b: SparkBox): { line: string; area: string; band: string } {
	const yOf = (v: number) => r1(b.height - Math.min(max > 0 ? v / max : 0, 1) * b.height);
	const runs: Pt[][] = [];
	let run: Pt[] = [];
	let last = -Infinity;
	for (const s of samples) {
		const v = kind === "memory" ? s.memory_mib : kind === "cpu" ? s.cpu_milli : s.memory_limit_mib;
		const hi = kind === "memory" ? s.memory_max_mib : kind === "cpu" ? s.cpu_max_milli : undefined;
		if (v === undefined || s.at_ms - last > b.gapMs) {
			if (run.length) runs.push(run);
			run = [];
		}
		last = s.at_ms;
		if (v === undefined) continue;
		run.push({ x: xOf(s.at_ms, b.from, b.to, b.width), y: yOf(v), top: hi === undefined ? null : yOf(Math.max(hi, v)) });
	}
	if (run.length) runs.push(run);
	const path = (r: Pt[], y: (p: Pt) => number = (p) => p.y) => r.map((p, i) => `${i ? "L" : "M"}${p.x} ${y(p)}`).join("");
	const dot = (r: Pt[]) => (r.length === 1 ? "h0" : "");
	const back = (r: Pt[]) => [...r].reverse().map((p) => `L${p.x} ${p.y}`).join("");
	return {
		line: runs.map((r) => path(r) + dot(r)).join(""),
		area: runs.map((r) => `${path(r)}L${r[r.length - 1].x} ${b.height}L${r[0].x} ${b.height}Z`).join(""),
		band: runs
			.filter((r) => r.some((p) => p.top !== null))
			.map((r) => `${path(r, (p) => p.top ?? p.y)}${back(r)}Z`)
			.join(""),
	};
}

/** Where the out-of-memory kills between `from` and `to` fall on a graph, oldest first; kills within a second are one. */
export function oomTicks(times: number[], from: number, to: number, width: number): number[] {
	return marks([], times, from, to, width).map((m) => m.x);
}

export interface Mark {
	at: number;
	x: number;
	kind: VitalsEvent["kind"];
	event?: VitalsEvent;
}

/** Kills (the answer's list and its events, each once: within a second is the same kill) and starts, stops and resizes between `from` and `to`. */
function inRange(events: VitalsEvent[], ooms: number[], from: number, to: number): VitalsEvent[] {
	const all = [...events, ...ooms.map((at_ms) => ({ at_ms, kind: "oom" as const }))].filter((e) => e.at_ms >= from && e.at_ms <= to).sort((a, b) => a.at_ms - b.at_ms);
	return all.filter((e, i) => e.kind !== "oom" || !all.slice(0, i).some((p) => p.kind === "oom" && e.at_ms - p.at_ms <= 1000));
}

/** Where a range's events fall on a graph `width` wide, oldest first. */
export function marks(events: VitalsEvent[], ooms: number[], from: number, to: number, width: number): Mark[] {
	return inRange(events, ooms, from, to).map((e) => ({ at: e.at_ms, x: xOf(e.at_ms, from, to, width), kind: e.kind, event: e }));
}

/** A range's peaks: memory against the limit at the time (each point's highest where summarized), CPU in cores, and its kills. */
export function rangeFacts(
	samples: Vitals[],
	events: VitalsEvent[],
	ooms: number[],
	from: number,
	to: number,
	limitMib: number,
): { memory: { used: string; limit: string; percent: number } | null; cpu: string | null; kills: number } {
	let peak: Vitals | null = null;
	let cpu = -1;
	const high = (s: Vitals) => s.memory_max_mib ?? s.memory_mib ?? -1;
	for (const s of samples) {
		if (s.at_ms < from || s.at_ms > to) continue;
		if (high(s) >= 0 && (!peak || high(s) > high(peak))) peak = s;
		cpu = Math.max(cpu, s.cpu_max_milli ?? s.cpu_milli ?? -1);
	}
	const limit = peak?.memory_limit_mib ?? limitMib;
	return {
		memory: peak ? { used: size(high(peak)), limit: size(limit), percent: Math.round((high(peak) / limit) * 100) } : null,
		cpu: cpu >= 0 ? cpuText(cpu) : null,
		kills: inRange(events, ooms, from, to).filter((e) => e.kind === "oom").length,
	};
}

export type Range = "live" | "1h" | "24h" | "7d" | "30d" | "all";

const HOUR = 3_600_000;
/** How far back each range reaches; null for all of it. */
const SPAN: Record<Range, number | null> = { live: WINDOW_MS, "1h": HOUR, "24h": 24 * HOUR, "7d": 7 * 24 * HOUR, "30d": 30 * 24 * HOUR, all: null };

export const RANGES: { value: Range; label: string }[] = [
	{ value: "live", label: "Live" },
	{ value: "1h", label: "1h" },
	{ value: "24h", label: "24h" },
	{ value: "7d", label: "7d" },
	{ value: "30d", label: "30d" },
	{ value: "all", label: "All" },
];

/** The `vitals` request's range fields: none for live (the last 15 minutes raw), else the span and how many points to draw. */
export function rangeQuery(range: Range, now: number, maxPoints: number): { from_ms?: number; to_ms?: number; max_points?: number } {
	if (range === "live") return {};
	const span = SPAN[range];
	return { from_ms: span === null ? 0 : now - span, to_ms: now, max_points: maxPoints };
}

/** What the answer said about its range. A machine that keeps only 15 minutes sends no `step_ms`. */
type Answer = { step_ms?: number; samples: Vitals[]; kept_from_ms?: number };

/** The time the graph spans, and whether the machine was too old to answer the range (it then sent 15 minutes). */
export function rangeSpan(range: Range, now: number, a: Answer): { from: number; to: number; old: boolean } {
	const old = range !== "live" && a.step_ms === undefined;
	const span = old ? WINDOW_MS : SPAN[range];
	const from = span !== null ? now - span : (a.kept_from_ms ?? a.samples[0]?.at_ms ?? now - WINDOW_MS);
	return { from, to: now, old };
}

const MIN = 60_000;
const DAY = 24 * HOUR;
const STEPS = [1, 2, 5, 10, 15, 30].map((m) => m * MIN).concat([1, 2, 3, 6, 12].map((h) => h * HOUR), [1, 2, 3, 7, 14, 30, 60, 90].map((d) => d * DAY));
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/**
 * The time axis: the roundest times between `from` and `to`, no more than `most` of them, on the viewer's clock
 * (`offsetMs` ahead of UTC). Clock times within a day ("18:00"), the date at midnight and past a day ("8 Dec").
 */
export function timeTicks(from: number, to: number, most: number, offsetMs: number): { at: number; label: string }[] {
	const step = STEPS.find((s) => Math.floor((to - from) / s) + 1 <= most) ?? STEPS[STEPS.length - 1];
	const local = (t: number) => new Date(t + offsetMs);
	const label = (t: number) => {
		const d = local(t);
		const midnight = d.getUTCHours() === 0 && d.getUTCMinutes() === 0;
		if (step >= DAY || midnight) return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}`;
		return `${String(d.getUTCHours()).padStart(2, "0")}:${String(d.getUTCMinutes()).padStart(2, "0")}`;
	};
	const at: number[] = [];
	if (step >= DAY) {
		// Whole days, counted back from today's midnight, so the last mark is today.
		for (let t = Math.floor((to + offsetMs) / DAY) * DAY - offsetMs; t >= from; t -= step) at.unshift(t);
	} else for (let t = Math.ceil((from + offsetMs) / step) * step - offsetMs; t <= to; t += step) at.push(t);
	return at.map((t) => ({ at: t, label: label(t) }));
}

/** The longest gap a graph joins: two and a half points' worth (a summarized point's step, else the readings' pace, at least the usage stream's 3 s). */
export function joinWithin(a: { every_ms: number; step_ms?: number }): number {
	return 2.5 * (a.step_ms ? a.step_ms : Math.max(a.every_ms, 3000));
}

/**
 * What the graph shows for `range`: its own data once it has it, else what it showed `last` (still for the range
 * it came from, so its times stay right), marked waiting. A range switch then never blanks the graph.
 */
export function shown<H>(range: Range, own: H | null, last: { range: Range; h: H | null } | null): { range: Range; h: H | null; waiting: boolean } {
	if (own !== null) return { range, h: own, waiting: false };
	return { range: last?.range ?? range, h: last?.h ?? null, waiting: true };
}

/** Round steps for a value axis, in its unit (GB, MB or cores). */
const NICE = [0.1, 0.2, 0.5, 1, 2, 5].flatMap((s) => [s, s * 10, s * 100, s * 1000]).sort((a, b) => a - b);

/**
 * A value axis: round values from 0 up to `max` (MiB for memory, millicores for CPU), no more than `most` of them,
 * labelled in GB (MB under 1 GB) or cores.
 */
export function valueTicks(max: number, kind: "memory" | "cpu", most: number): { value: number; label: string }[] {
	const [per, unit] = kind === "cpu" ? [1000, "cores"] : max < 1024 ? [1, "MB"] : [1024, "GB"];
	const top = max / per;
	const step = NICE.find((s) => Math.floor(top / s + 1e-9) + 1 <= most) ?? NICE[NICE.length - 1];
	const out: { value: number; label: string }[] = [];
	for (let k = 0; k * step <= top + 1e-9; k++) {
		const n = Math.round(k * step * 100) / 100;
		out.push({ value: n * per, label: n === 0 ? "0" : `${n} ${unit === "cores" && n === 1 ? "core" : unit}` });
	}
	return out;
}

/** The time axis as drawn: its round times, the last mark Now at the right edge (a time closer than this share of the width to it gives way). */
export function axisTicks(from: number, to: number, most: number, offsetMs: number): { at: number; label: string }[] {
	const near = (to - from) * 0.15;
	return [...timeTicks(from, to, most, offsetMs).filter((t) => to - t.at >= near), { at: to, label: "Now" }];
}

/**
 * What the crosshair at `at` reads: the reading nearest it (none when the nearest is more than half the joined gap
 * away: the line is broken there) and the marks within `tolMs` of it. `samples` are oldest first.
 */
export function hover(samples: Vitals[], ms: Mark[], at: number, gapMs: number, tolMs: number): { sample: Vitals | null; events: Mark[] } {
	let lo = 0;
	let hi = samples.length;
	while (lo < hi) {
		const mid = (lo + hi) >> 1;
		if (samples[mid].at_ms < at) lo = mid + 1;
		else hi = mid;
	}
	const near = [samples[lo - 1], samples[lo]].filter((s): s is Vitals => !!s).sort((a, b) => Math.abs(a.at_ms - at) - Math.abs(b.at_ms - at))[0];
	return { sample: near && Math.abs(near.at_ms - at) <= gapMs / 2 ? near : null, events: ms.filter((m) => Math.abs(m.at - at) <= tolMs) };
}

/** The reading the crosshair moves to with an arrow key: the next one in `dir` from `at` (from nowhere, the newest), staying at the ends. */
export function stepTo(samples: Vitals[], at: number | null, dir: -1 | 1): number | null {
	if (!samples.length) return null;
	if (at === null) return samples[samples.length - 1].at_ms;
	if (dir < 0) {
		for (let i = samples.length - 1; i >= 0; i--) if (samples[i].at_ms < at) return samples[i].at_ms;
		return samples[0].at_ms;
	}
	for (const s of samples) if (s.at_ms > at) return s.at_ms;
	return samples[samples.length - 1].at_ms;
}

/** One number in the limit's unit: GB to a tenth, or whole MB under 1 GB. */
const inUnit = (mib: number, limit: number) => (limit < 1024 ? String(Math.round(mib)) : (mib / 1024).toFixed(1));

/**
 * The readout row above the charts, for one reading: "Memory 5.9 GB of 8 GB (max 6.3)", "CPU 1.40 cores (max 1.9)",
 * against the limit the sandbox had then, and the memory's tone there. Null: there was no reading (stopped, or not sending).
 */
export function readout(s: Vitals | null, policyMib: number): { memory: string; cpu: string; tone: VitalsTone } {
	if (!s) return { memory: "No readings here: stopped or not sending", cpu: "", tone: "ok" };
	const limit = limitOf(s, policyMib);
	const unit = limit < 1024 ? "MB" : "GB";
	const max = (v: number | undefined, f: (n: number) => string) => (v === undefined ? "" : ` (max ${f(v)})`);
	const m = s.memory_mib;
	const c = s.cpu_milli;
	return {
		memory: m === undefined ? "Memory not measured" : `Memory ${inUnit(m, limit)} ${unit} of ${size(limit)}${max(s.memory_max_mib, (v) => inUnit(v, limit))}`,
		cpu: c === undefined ? "CPU not measured" : `CPU ${(c / 1000).toFixed(2)} ${c === 1000 ? "core" : "cores"}${max(s.cpu_max_milli, (v) => (v / 1000).toFixed(1))}`,
		tone: m === undefined ? "ok" : memoryTone(Math.min(m / Math.max(limit, 1), 1)),
	};
}

/**
 * Where memory runs amber or red: the times its readings pass 85% or 95% of the limit they had then. Each reading
 * holds from halfway to its neighbours (only those joined to it, `gapMs` or nearer); same-tone neighbours run together.
 */
export function toneSpans(samples: Vitals[], policyMib: number, gapMs: number): { from: number; to: number; tone: VitalsTone }[] {
	const out: { from: number; to: number; tone: VitalsTone }[] = [];
	samples.forEach((s, i) => {
		if (s.memory_mib === undefined) return;
		const tone = memoryTone(Math.min(s.memory_mib / Math.max(limitOf(s, policyMib), 1), 1));
		if (tone === "ok") return;
		const prev = samples[i - 1];
		const next = samples[i + 1];
		const from = prev && s.at_ms - prev.at_ms <= gapMs ? (prev.at_ms + s.at_ms) / 2 : s.at_ms;
		const to = next && next.at_ms - s.at_ms <= gapMs ? (s.at_ms + next.at_ms) / 2 : s.at_ms;
		const last = out[out.length - 1];
		if (last && last.tone === tone && last.to === from) last.to = to;
		else out.push({ from, to, tone });
	});
	return out;
}

const PANEL_KEY = "dine.vitals.panel";
type Store = { getItem(k: string): string | null; setItem(k: string, v: string): void };

/** Whether the history panel was open and on which range, on this device; closed on Live when unknown or unreadable. */
export function loadPanel(store: Store): { open: boolean; range: Range } {
	try {
		const v = JSON.parse(store.getItem(PANEL_KEY) ?? "null") as { open?: unknown; range?: unknown } | null;
		if (!v || typeof v !== "object") return { open: false, range: "live" };
		return { open: v.open === true, range: RANGES.some((r) => r.value === v.range) ? (v.range as Range) : "live" };
	} catch {
		return { open: false, range: "live" };
	}
}

export function savePanel(store: Store, v: { open: boolean; range: Range }) {
	try {
		store.setItem(PANEL_KEY, JSON.stringify(v));
	} catch {}
}

/**
 * Where the history popover sits (fixed, in window pixels): above its anchor in the footer, its right edge on the
 * anchor's, at most `want` and inside the window less a `gutter`, so it covers the terminal without moving it.
 */
export function popoverBox(
	anchor: { left: number; right: number; top: number },
	view: { width: number; height: number },
	want: { width: number; height: number },
	gutter = 16,
	gap = 8,
): { left: number; bottom: number; width: number; height: number } {
	const width = Math.min(want.width, view.width - 2 * gutter);
	const left = Math.min(Math.max(anchor.right - width, gutter), view.width - gutter - width);
	return { left, bottom: view.height - anchor.top + gap, width, height: Math.max(0, Math.min(want.height, anchor.top - gap - gutter)) };
}
