// Sandboxes' CPU and memory in the demo: a reading for each usage sample and
// history for the `vitals` request. On workstation the web sandbox climbs
// towards its limit (amber) and is four days old with a resize; the docs one
// is nine days old, was killed for memory on three earlier days and again two
// minutes ago, and was stopped twice; search is busy and the rest idle. rack's
// dine keeps only 15 minutes; studio's does not know the request at all.

import type { Request, Response, Vitals, VitalsEvent, WorkspaceInfo } from "./types";

const GiB = 1024;
const HOUR = 3_600_000;
/** How often the demo's dined keeps a reading. */
const EVERY_MS = 3000;
const WINDOW_MS = 15 * 60_000;

/** Memory over time: `minsAgo` to MiB. `cpu` in thousandths of a core. */
interface Spec {
	limit: number;
	memory: (minsAgo: number, oomMinsAgo: number | null) => number;
	cpu: (minsAgo: number) => number;
	/** Minutes ago of a stretch with no readings (the machine was busy), as [from, to]. */
	gap?: [number, number];
	/** Its life past the last 15 minutes, in hours ago. */
	life?: Life;
}

interface Life {
	born: number;
	/** Stretches it was stopped, [stopped, started again]. */
	stopped?: [number, number][];
	ooms?: number[];
	resize?: { at: number; from: number };
	/** Memory before the last 15 minutes; else the recent pattern, repeated. */
	memory?: (hoursAgo: number) => number;
}

/** A small repeatable wobble, so lines look measured, not drawn. */
const wob = (t: number, k: number) => Math.sin(t * 2.3 + k) * 0.5 + Math.sin(t * 0.9 + k * 3) * 0.3 + Math.sin(t * 11.3 + k * 5) * 0.2;

const SPECS: Record<string, Spec> = {
	// Needs you: idle at the prompt.
	a1b2c3d4: { limit: 4 * GiB, memory: (t) => 1650 + wob(t, 1) * 30, cpu: (t) => 40 + wob(t, 2) * 20, life: { born: 3 } },
	// A test suite growing its heap: amber near 8 GB.
	e5f6a7b8: {
		limit: 8 * GiB,
		memory: (t) => 7250 - t * 175 + wob(t, 3) * 90,
		cpu: (t) => 1500 + wob(t, 4) * 400,
		life: { born: 96, stopped: [[70, 62]], resize: { at: 48, from: 6 * GiB }, memory: (h) => (h > 48 ? 3400 : 4300) + Math.sin((h / 24) * 2 * Math.PI) * 900 + wob(h * 6, 3) * 250 },
	},
	// Grew to its 2 GB in a link, was killed two minutes ago and dropped back.
	c9d0e1f2: {
		limit: 2 * GiB,
		memory: (t, oom) => (oom !== null && t < oom ? 820 + wob(t, 5) * 25 : Math.min(2040, 1150 + (15 - t) * 75 + wob(t, 6) * 40)),
		cpu: (t) => 60 + wob(t, 7) * 30,
		life: { born: 216, stopped: [[118, 106], [68, 57]], ooms: [141, 76, 26], memory: (h) => ramp(h, [141, 76, 26]) },
	},
	// Rebuilding an index: sawtooth memory, CPU near its 2 cores.
	f4a5b6c7: { limit: 4 * GiB, memory: (t) => 1900 + ((15 - t) % 4) * 180 + wob(t, 8) * 40, cpu: (t) => 1750 + wob(t, 9) * 200, life: { born: 5 } },
	d1e2f3a4: { limit: 2 * GiB, memory: (t) => 410 + wob(t, 10) * 10, cpu: (t) => 15 + wob(t, 11) * 10, life: { born: 30, stopped: [[20, 8]] } },
	r3dt3am1: { limit: 2 * GiB, memory: (t) => 1100 + wob(t, 12) * 60, cpu: (t) => 600 + wob(t, 13) * 250, life: { born: 1.5 } },
	// Waits on its helper; its machine skipped a minute of readings.
	p4r3nt01: { limit: 8 * GiB, memory: (t) => 3400 + wob(t, 14) * 120, cpu: (t) => 900 + wob(t, 15) * 300, gap: [6, 5], life: { born: 6 } },
};

/** Memory that climbs to the 2 GB limit over the ten hours before each kill (hours ago), then falls back. */
function ramp(h: number, kills: number[]): number {
	const next = kills.filter((k) => k < h).sort((a, b) => b - a)[0];
	const quiet = 820 + wob(h * 4, 5) * 40;
	if (next === undefined || h - next > 10) return quiet;
	return 820 + (2040 - 820) * (1 - (h - next) / 10) + wob(h * 9, 6) * 30;
}

/** A sandbox the table does not name: flat at what its listing says it uses, or a quiet 1 GB. */
function specOf(w: WorkspaceInfo): Spec {
	const known = SPECS[w.id];
	if (known) return known;
	const base = w.memory?.used_mib ?? GiB;
	return { limit: w.policy.memory_mib, memory: (t) => base + wob(t, base) * 40, cpu: (t) => 200 + wob(t, base) * 100 };
}

const oomMinsAgo = (w: WorkspaceInfo, now: number) => (w.oom ? (now - w.oom.at_ms) / 60_000 : null);

/** The guest's memory size in the demo (a sandbox the table names has its own). */
export function demoLimit(w: WorkspaceInfo): number {
	return specOf(w).limit;
}

/** A running sandbox's reading now, for a usage sample; `tick` moves it a little each sample. */
export function demoReading(w: WorkspaceInfo, tick: number, now = Date.now()): { memory_mib: number; cpu_milli: number; memory_limit_mib: number } {
	const s = specOf(w);
	// Within the last minute, round and round, so a long-open demo never drifts off.
	const t = (tick % 12) / -12;
	return { memory_mib: Math.round(Math.min(s.memory(t, oomMinsAgo(w, now)), s.limit)), cpu_milli: Math.max(0, Math.round(s.cpu(t))), memory_limit_mib: s.limit };
}

/** A repeatable 0 to 1 for the n-th point, for spikes. */
const noise = (n: number) => {
	const x = Math.sin(n * 12.9898) * 43758.5453;
	return x - Math.floor(x);
};

const lifeOf = (s: Spec): Life => s.life ?? { born: 2 };

/** Memory, CPU and the limit at `at`, or null when the sandbox was stopped or not yet made. */
function readingAt(w: WorkspaceInfo, s: Spec, at: number, now: number): { memory: number; cpu: number; limit: number } | null {
	const h = (now - at) / HOUR;
	const life = lifeOf(s);
	if (h > life.born || life.stopped?.some(([a, b]) => h <= a && h >= b)) return null;
	const t = h * 60;
	if (t <= 15 && s.gap && t <= s.gap[0] && t >= s.gap[1]) return null;
	const limit = life.resize && h > life.resize.at ? life.resize.from : s.limit;
	const memory = t <= 15 ? s.memory(t, oomMinsAgo(w, now)) : life.memory ? life.memory(h) : s.memory(t % 15, null);
	return { memory: Math.round(Math.min(Math.max(memory, 0), limit)), cpu: Math.max(0, Math.round(s.cpu(t))), limit };
}

/** Starts, stops, kills and the resize, oldest first. */
function eventsOf(w: WorkspaceInfo, s: Spec, now: number): VitalsEvent[] {
	const life = lifeOf(s);
	const at = (h: number) => Math.round(now - h * HOUR);
	const out: VitalsEvent[] = [{ at_ms: at(life.born), kind: "start" }];
	for (const [a, b] of life.stopped ?? []) out.push({ at_ms: at(a), kind: "stop" }, { at_ms: at(b), kind: "start" });
	for (const k of life.ooms ?? []) out.push({ at_ms: at(k), kind: "oom", process: k % 2 ? "node" : "link" });
	if (w.oom) out.push({ at_ms: w.oom.at_ms, kind: "oom", process: w.oom.process });
	if (life.resize) out.push({ at_ms: at(life.resize.at), kind: "resize", memory_limit_mib: s.limit });
	return out.sort((a, b) => a.at_ms - b.at_ms);
}

/**
 * The `vitals` answer. Without a range: a reading every 3 s for the last 15 minutes. With one: the span from when
 * the sandbox was made, raw when it fits in `max_points` within the last day, else summarized (average and highest)
 * to at most that many points, a minute at least past the last day. rack's older dine sends 15 minutes whatever it is asked.
 */
export function demoVitals(w: WorkspaceInfo, req: Extract<Request, { op: "vitals" }>, old = false, now = Date.now()): Response {
	const s = specOf(w);
	const born = now - lifeOf(s).born * HOUR;
	const events = eventsOf(w, s, now);
	const point = (at: number): Vitals | null => {
		const r = readingAt(w, s, at, now);
		return r && { at_ms: at, memory_mib: r.memory, memory_limit_mib: r.limit, cpu_milli: r.cpu };
	};
	if (old || req.from_ms === undefined) {
		const samples: Vitals[] = [];
		for (let at = now - WINDOW_MS + EVERY_MS; at < now; at += EVERY_MS) {
			const p = point(at);
			if (p) samples.push(p);
		}
		const ooms = w.oom && now - w.oom.at_ms < WINDOW_MS ? [w.oom.at_ms] : [];
		if (old) return { result: "vitals", workspace: w.id, every_ms: EVERY_MS, samples, ooms };
		return { result: "vitals", workspace: w.id, every_ms: EVERY_MS, step_ms: 0, samples, ooms, events: events.filter((e) => e.at_ms >= now - WINDOW_MS), kept_from_ms: born };
	}
	const from = Math.max(req.from_ms, born);
	const to = Math.min(req.to_ms ?? now, now);
	const most = req.max_points ?? 1000;
	const raw = to - from <= 24 * HOUR && (to - from) / EVERY_MS <= most;
	let step = raw ? 0 : Math.ceil((to - from) / most / 1000) * 1000;
	if (!raw && from < now - 24 * HOUR) step = Math.max(step, 60_000);
	const samples: Vitals[] = [];
	if (raw) {
		for (let at = Math.ceil(from / EVERY_MS) * EVERY_MS; at <= to; at += EVERY_MS) {
			const p = point(at);
			if (p) samples.push(p);
		}
	} else {
		for (let b = from, n = 0; b < to; b += step, n++) {
			const subs = [0, 0.2, 0.4, 0.6, 0.8].map((f) => readingAt(w, s, b + f * step, now)).filter((r) => r !== null);
			if (!subs.length) continue;
			const limit = subs[subs.length - 1].limit;
			const avg = (k: "memory" | "cpu") => Math.round(subs.reduce((t, r) => t + r[k], 0) / subs.length);
			const spike = noise(n) > 0.92 ? 0.12 : 0.03 * noise(n + 7);
			samples.push({
				at_ms: b + step / 2,
				memory_mib: avg("memory"),
				memory_max_mib: Math.min(limit, Math.round(Math.max(...subs.map((r) => r.memory)) + spike * limit)),
				memory_limit_mib: limit,
				cpu_milli: avg("cpu"),
				cpu_max_milli: Math.round(Math.max(...subs.map((r) => r.cpu)) * (1.05 + spike)),
			});
		}
	}
	const inside = events.filter((e) => e.at_ms >= from && e.at_ms <= to);
	return { result: "vitals", workspace: w.id, every_ms: EVERY_MS, step_ms: step, samples, ooms: inside.filter((e) => e.kind === "oom").map((e) => e.at_ms), events: inside, kept_from_ms: born };
}
