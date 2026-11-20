import { test } from "node:test";
import assert from "node:assert/strict";
import { axisTicks, hover, popoverBox, loadPanel, readout, savePanel, stepTo, toneSpans, fromUsage, shown, valueTicks, joinWithin, latest, marks, merge, oomTicks, rangeFacts, rangeQuery, rangeSpan, reading, spark, timeTicks, WINDOW_MS } from "./vitals.ts";
import type { SandboxUsage, WorkspaceInfo } from "./types";

const NOW = 1_000_000_000;
const at = (secsAgo: number, memory_mib = 100) => ({ at_ms: NOW - secsAgo * 1000, memory_mib });

test("history and live samples join oldest first, one per instant, the live one winning", () => {
	const history = [at(9), at(6), at(3, 100)];
	const live = [at(3, 120), at(0)];
	const out = merge(history, live, NOW);
	assert.deepEqual(out.map((s) => s.at_ms), [NOW - 9000, NOW - 6000, NOW - 3000, NOW]);
	assert.equal(out[2].memory_mib, 120);
});

test("samples older than the 15 minute window fall off", () => {
	const out = merge([{ at_ms: NOW - WINDOW_MS - 1 }, { at_ms: NOW - WINDOW_MS }], [], NOW);
	assert.deepEqual(out.map((s) => s.at_ms), [NOW - WINDOW_MS]);
});

test("memory reads against the guest's size now, else the configured size", () => {
	assert.equal(reading({ at_ms: NOW, memory_mib: 6042, memory_limit_mib: 8192 }, 2048).memory?.text, "5.9 / 8 GB");
	assert.equal(reading({ at_ms: NOW, memory_mib: 900 }, 2048).memory?.text, "0.9 / 2 GB");
	assert.equal(reading({ at_ms: NOW, memory_mib: 300, memory_limit_mib: 512 }, 2048).memory?.text, "300 / 512 MB");
	assert.equal(reading({ at_ms: NOW, memory_mib: 1536, memory_limit_mib: 1536 }, 2048).memory?.text, "1.5 / 1.5 GB");
	assert.equal(reading({ at_ms: NOW, memory_mib: 6042, memory_limit_mib: 8192 }, 2048).memory?.used, "5.9 GB");
	assert.equal(reading({ at_ms: NOW, memory_mib: 300, memory_limit_mib: 512 }, 2048).memory?.used, "300 MB");
});

test("memory warns from 85% of the limit and turns to danger from 95%", () => {
	const tone = (used: number) => reading({ at_ms: NOW, memory_mib: used, memory_limit_mib: 1000 }, 0).memory?.tone;
	assert.deepEqual([tone(849), tone(850), tone(949), tone(950), tone(1200)], ["ok", "warn", "warn", "danger", "danger"]);
	assert.equal(reading({ at_ms: NOW, memory_mib: 1200, memory_limit_mib: 1000 }, 0).memory?.fraction, 1);
});

test("CPU reads in cores; an unmeasured part reads as nothing", () => {
	assert.equal(reading({ at_ms: NOW, cpu_milli: 1375 }, 2048).cpu?.text, "1.4 cores");
	assert.equal(reading({ at_ms: NOW, cpu_milli: 1000 }, 2048).cpu?.text, "1 core");
	assert.equal(reading({ at_ms: NOW, cpu_milli: 30 }, 2048).cpu?.text, "< 0.1 cores");
	assert.equal(reading({ at_ms: NOW, cpu_milli: 0 }, 2048).cpu?.text, "0 cores");
	assert.equal(reading({ at_ms: NOW, cpu_milli: 1375 }, 2048).memory, null);
	assert.deepEqual(reading(null, 2048), { memory: null, cpu: null });
});

const sandbox = (over: Partial<SandboxUsage> = {}): SandboxUsage => ({ workspace: "w1", state: "running", memory_mib: 700, cpu_milli: 250, size: { cpus: 2, memory_mib: 2048 }, ...over });

test("a usage sample becomes a reading stamped when it arrived, unmeasured parts left out", () => {
	assert.deepEqual(fromUsage(sandbox({ memory_limit_mib: 4096 }), NOW), { at_ms: NOW, memory_mib: 700, cpu_milli: 250, memory_limit_mib: 4096 });
	assert.deepEqual(fromUsage(sandbox({ memory_mib: null, cpu_milli: null }), NOW), { at_ms: NOW });
});

test("the list reads a sandbox from the usage stream, else from its latest reading, and a stopped one reads as nothing", () => {
	const u = { sandboxes: [sandbox()] };
	const w = (over: Partial<WorkspaceInfo> = {}) => ({ id: "w1", state: "running", vitals: { at_ms: 5, memory_mib: 100 }, ...over }) as WorkspaceInfo;
	assert.equal(latest(u, w(), NOW)?.memory_mib, 700);
	assert.equal(latest(undefined, w(), NOW)?.memory_mib, 100);
	assert.equal(latest(u, w({ id: "w2" }), NOW)?.memory_mib, 100);
	assert.equal(latest(u, w({ state: "stopped" }), NOW), null);
});

const box = { from: NOW - WINDOW_MS, to: NOW, width: 150, height: 20, gapMs: 10_000 };
const mem = (msAgo: number, memory_mib?: number) => ({ at_ms: NOW - msAgo, ...(memory_mib === undefined ? {} : { memory_mib }) });

test("the line runs from the window's start on the left to now on the right, the limit at the top", () => {
	const s = spark([mem(WINDOW_MS, 0), mem(WINDOW_MS / 2, 512), mem(0, 1024)], "memory", 1024, { ...box, gapMs: WINDOW_MS });
	assert.equal(s.line, "M0 20L75 10L150 0");
	assert.equal(s.area, "M0 20L75 10L150 0L150 20L0 20Z");
});

test("use past the limit is drawn at the top, not above it", () => {
	assert.equal(spark([mem(6000, 2048), mem(3000, 2048)], "memory", 1024, box).line, "M149 0L149.5 0");
});

test("the line breaks where readings are missing or too far apart, and a lone reading is a dot", () => {
	const s = spark([mem(66_000, 0), mem(63_000, 0), mem(60_000), mem(57_000, 0), mem(30_000, 0), mem(27_000, 0)], "memory", 1024, box);
	assert.equal(s.line, "M139 20L139.5 20M140.5 20h0M145 20L145.5 20");
});

test("CPU scales to its cores", () => {
	assert.equal(spark([{ at_ms: NOW, cpu_milli: 1000 }], "cpu", 2000, box).line, "M150 10h0");
});

test("out-of-memory kills in the window are ticks at their time, once each, oldest first", () => {
	assert.deepEqual(oomTicks([NOW - WINDOW_MS / 3, NOW - 60_000, NOW - 60_500, NOW - WINDOW_MS - 1], NOW - WINDOW_MS, NOW, 150), [100, 139.9]);
});

test("a summarized range draws its average as the line and a band up to each point's highest", () => {
	const pts = [
		{ at_ms: NOW - WINDOW_MS, memory_mib: 256, memory_max_mib: 768 },
		{ at_ms: NOW, memory_mib: 512, memory_max_mib: 1024 },
	];
	const s = spark(pts, "memory", 1024, { ...box, gapMs: WINDOW_MS });
	assert.equal(s.line, "M0 15L150 10");
	assert.equal(s.band, "M0 5L150 0L150 10L0 15Z");
	assert.equal(spark([mem(6000, 512), mem(3000, 512)], "memory", 1024, box).band, "");
});

const H = 3_600_000;

test("live asks as before; a range asks for its span, summarized to the points the graph can draw", () => {
	assert.deepEqual(rangeQuery("live", NOW, 600), {});
	assert.deepEqual(rangeQuery("24h", NOW, 600), { from_ms: NOW - 24 * H, to_ms: NOW, max_points: 600 });
	assert.deepEqual(rangeQuery("all", NOW, 600), { from_ms: 0, to_ms: NOW, max_points: 600 });
});

test("the graph spans its range; all starts where the machine's history does", () => {
	const answer = { step_ms: 60_000, samples: [{ at_ms: NOW - 50 * H }] };
	assert.deepEqual(rangeSpan("live", NOW, { step_ms: 0, samples: [] }), { from: NOW - WINDOW_MS, to: NOW, old: false });
	assert.deepEqual(rangeSpan("7d", NOW, answer), { from: NOW - 168 * H, to: NOW, old: false });
	assert.deepEqual(rangeSpan("all", NOW, { ...answer, kept_from_ms: NOW - 80 * H }), { from: NOW - 80 * H, to: NOW, old: false });
	assert.deepEqual(rangeSpan("all", NOW, answer), { from: NOW - 50 * H, to: NOW, old: false });
});

test("a machine that keeps only 15 minutes answers any range with them: the graph shows those, and says so", () => {
	assert.deepEqual(rangeSpan("30d", NOW, { samples: [{ at_ms: NOW - 60_000 }] }), { from: NOW - WINDOW_MS, to: NOW, old: true });
	assert.equal(rangeSpan("live", NOW, { samples: [] }).old, false);
});

const T0 = Date.UTC(2026, 11, 8, 12, 0); // 8 Dec 2026, 12:00 UTC

test("the time axis labels round times that fit, clock times within a day, dates past it", () => {
	assert.deepEqual(timeTicks(T0 - WINDOW_MS, T0, 4, 0), [
		{ at: T0 - 15 * 60_000, label: "11:45" },
		{ at: T0 - 10 * 60_000, label: "11:50" },
		{ at: T0 - 5 * 60_000, label: "11:55" },
		{ at: T0, label: "12:00" },
	]);
	assert.deepEqual(timeTicks(T0 - 24 * H, T0, 5, 0).map((t) => t.label), ["12:00", "18:00", "8 Dec", "06:00", "12:00"]);
	assert.deepEqual(timeTicks(T0 - 7 * 24 * H, T0, 4, 0).map((t) => t.label), ["2 Dec", "4 Dec", "6 Dec", "8 Dec"]);
});

test("the axis follows the viewer's clock", () => {
	assert.deepEqual(timeTicks(T0 - 60 * 60_000, T0, 3, 60 * 60_000).map((t) => t.label), ["12:00", "12:30", "13:00"]);
});

test("a range's marks: each kill once (from the kill list or the events), starts, stops and resizes, oldest first", () => {
	const events = [
		{ at_ms: NOW - 40 * H, kind: "start" as const },
		{ at_ms: NOW - 30 * H, kind: "oom" as const, process: "node" },
		{ at_ms: NOW - 20 * H, kind: "resize" as const, memory_limit_mib: 4096 },
		{ at_ms: NOW - 50 * H, kind: "stop" as const },
	];
	const m = marks(events, [NOW - 30 * H + 200, NOW - 10 * H], NOW - 48 * H, NOW, 480);
	assert.deepEqual(m.map((x) => [x.kind, x.x]), [["start", 80], ["oom", 180], ["resize", 280], ["oom", 380]]);
});

test("a range's peaks: memory against the limit at the time, CPU in cores, and how many kills it holds", () => {
	const pts = [
		{ at_ms: NOW - 3 * H, memory_mib: 2000, memory_max_mib: 3900, memory_limit_mib: 4096, cpu_milli: 300 },
		{ at_ms: NOW - 2 * H, memory_mib: 2100, cpu_milli: 900, cpu_max_milli: 1620 },
		{ at_ms: NOW - 30 * H, memory_mib: 4000, cpu_milli: 4000 },
	];
	assert.deepEqual(rangeFacts(pts, [], [NOW - 2 * H, NOW - 2 * H + 300], NOW - 24 * H, NOW, 8192), { memory: { used: "3.8 GB", limit: "4 GB", percent: 95 }, cpu: "1.6 cores", kills: 1 });
	assert.deepEqual(rangeFacts([], [], [], NOW - H, NOW, 2048), { memory: null, cpu: null, kills: 0 });
	assert.equal(rangeFacts([], [{ at_ms: NOW - 1, kind: "oom" }], [NOW - 5 * H], NOW - 24 * H, NOW, 2048).kills, 2);
});

test("points are joined across a missed point or two, not across a stretch the machine was off or the sandbox stopped", () => {
	assert.equal(joinWithin({ every_ms: 3000, step_ms: 0 }), 7500);
	assert.equal(joinWithin({ every_ms: 5000 }), 12_500);
	assert.equal(joinWithin({ every_ms: 3000, step_ms: 600_000 }), 1_500_000);
});

test("the limit is drawn as its own line over time, so a resize shows as a step", () => {
	const pts = [
		{ at_ms: NOW - WINDOW_MS, memory_mib: 100, memory_limit_mib: 512 },
		{ at_ms: NOW, memory_mib: 100, memory_limit_mib: 1024 },
	];
	assert.equal(spark(pts, "limit", 1024, { ...box, gapMs: WINDOW_MS }).line, "M0 10L150 0");
});

test("switching range keeps the last range's data on screen, marked waiting, until the new range answers", () => {
	const day = { samples: [mem(H, 500)] };
	const before = shown("24h", day, null);
	assert.deepEqual(before, { range: "24h", h: day, waiting: false });
	assert.deepEqual(shown("7d", null, before), { range: "24h", h: day, waiting: true });
	const week = { samples: [mem(100 * H, 700)] };
	assert.deepEqual(shown("7d", week, before), { range: "7d", h: week, waiting: false });
	assert.deepEqual(shown("7d", null, null), { range: "7d", h: null, waiting: true });
});

test("the memory axis marks round sizes in the limit's unit, up to the top", () => {
	const labels = (max: number, most = 5) => valueTicks(max, "memory", most).map((t) => t.label);
	assert.deepEqual(labels(2048, 3), ["0", "1 GB", "2 GB"]);
	assert.deepEqual(labels(8192), ["0", "2 GB", "4 GB", "6 GB", "8 GB"]);
	assert.deepEqual(labels(1536), ["0", "0.5 GB", "1 GB", "1.5 GB"]);
	assert.deepEqual(labels(512, 4), ["0", "200 MB", "400 MB"]);
	assert.deepEqual(valueTicks(2048, "memory", 3).map((t) => t.value), [0, 1024, 2048]);
});

test("the CPU axis marks whole or half cores, up to the sandbox's cores", () => {
	const labels = (max: number) => valueTicks(max, "cpu", 3).map((t) => t.label);
	assert.deepEqual(labels(2000), ["0", "1 core", "2 cores"]);
	assert.deepEqual(labels(4000), ["0", "2 cores", "4 cores"]);
	assert.deepEqual(labels(1000), ["0", "0.5 cores", "1 core"]);
	assert.deepEqual(valueTicks(16000, "cpu", 3).map((t) => t.value), [0, 10000]);
});

test("the time axis ends at now, labelled Now, dropping any round time too close to fit beside it", () => {
	assert.deepEqual(axisTicks(T0 - WINDOW_MS, T0, 4, 0).map((t) => t.label), ["11:45", "11:50", "11:55", "Now"]);
	assert.deepEqual(axisTicks(T0 - WINDOW_MS + 60_000, T0 + 60_000, 4, 0).map((t) => t.label), ["11:50", "11:55", "Now"]);
	assert.equal(axisTicks(T0 - H, T0 + 60_000, 4, 0).at(-1)?.at, T0 + 60_000);
});

test("the crosshair reads the reading nearest the pointer, none in a stretch without readings, and the events beside it", () => {
	const pts = [mem(60_000, 100), mem(57_000, 200), mem(54_000, 300), mem(20_000, 400)];
	const ms = marks([{ at_ms: NOW - 57_500, kind: "oom" }, { at_ms: NOW - 40_000, kind: "stop" }], [], NOW - 120_000, NOW, 600);
	const at = (msAgo: number) => hover(pts, ms, NOW - msAgo, 7500, 1000);
	assert.equal(at(56_000).sample?.memory_mib, 200);
	assert.equal(at(55_000).sample?.memory_mib, 300);
	assert.equal(at(70_000).sample, null);
	assert.equal(at(40_000).sample, null);
	assert.equal(at(19_000).sample?.memory_mib, 400);
	assert.deepEqual(at(57_000).events.map((m) => m.kind), ["oom"]);
	assert.deepEqual(at(40_200).events.map((m) => m.kind), ["stop"]);
	assert.deepEqual(at(30_000).events, []);
	assert.equal(hover([], [], NOW, 7500, 1000).sample, null);
});

test("arrow keys step the crosshair reading by reading; from nowhere, Left starts at the newest", () => {
	const pts = [{ at_ms: 100 }, { at_ms: 200 }, { at_ms: 400 }];
	assert.equal(stepTo(pts, null, -1), 400);
	assert.equal(stepTo(pts, 400, -1), 200);
	assert.equal(stepTo(pts, 250, 1), 400);
	assert.equal(stepTo(pts, 250, -1), 200);
	assert.equal(stepTo(pts, 100, -1), 100);
	assert.equal(stepTo(pts, 400, 1), 400);
	assert.equal(stepTo([], null, -1), null);
});

test("the readout row says memory against that moment's limit and CPU in cores, with each point's highest where summarized", () => {
	assert.deepEqual(readout({ at_ms: 0, memory_mib: 6042, memory_limit_mib: 8192, memory_max_mib: 6451, cpu_milli: 1400, cpu_max_milli: 1900 }, 2048), {
		memory: "Memory 5.9 GB of 8 GB (max 6.3)",
		cpu: "CPU 1.40 cores (max 1.9)",
		tone: "ok",
	});
	assert.deepEqual(readout({ at_ms: 0, memory_mib: 1950, cpu_milli: 30 }, 2048), { memory: "Memory 1.9 GB of 2 GB", cpu: "CPU 0.03 cores", tone: "danger" });
	assert.deepEqual(readout({ at_ms: 0, memory_mib: 400, memory_limit_mib: 512 }, 2048), { memory: "Memory 400 MB of 512 MB", cpu: "CPU not measured", tone: "ok" });
	assert.deepEqual(readout(null, 2048), { memory: "No readings here: stopped or not sending", cpu: "", tone: "ok" });
});

test("memory turns amber and red only where it passes 85% and 95% of the limit it had then", () => {
	const pts = [
		{ at_ms: 0, memory_mib: 500, memory_limit_mib: 1000 },
		{ at_ms: 10, memory_mib: 900, memory_limit_mib: 1000 },
		{ at_ms: 20, memory_mib: 960, memory_limit_mib: 1000 },
		{ at_ms: 30, memory_mib: 960, memory_limit_mib: 2000 },
		{ at_ms: 40, memory_mib: 900 },
	];
	// Each reading holds from halfway to the one before to halfway to the one after.
	assert.deepEqual(toneSpans(pts, 1000, 100), [
		{ from: 5, to: 15, tone: "warn" },
		{ from: 15, to: 25, tone: "danger" },
		{ from: 35, to: 40, tone: "warn" },
	]);
	// Readings too far apart to join hold only their own instant's neighbourhood, never across the gap.
	assert.deepEqual(toneSpans([{ at_ms: 0, memory_mib: 990 }, { at_ms: 1000, memory_mib: 990 }], 1000, 100), [
		{ from: 0, to: 0, tone: "danger" },
		{ from: 1000, to: 1000, tone: "danger" },
	]);
});

test("the panel's open state and range are remembered per device; anything unreadable gives closed on Live", () => {
	const mem = new Map<string, string>();
	const store = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
	assert.deepEqual(loadPanel(store), { open: false, range: "live" });
	savePanel(store, { open: true, range: "7d" });
	assert.deepEqual(loadPanel(store), { open: true, range: "7d" });
	mem.set("dine.vitals.panel", '{"open":true,"range":"1y"}');
	assert.deepEqual(loadPanel(store), { open: true, range: "live" });
	mem.set("dine.vitals.panel", "not json");
	assert.deepEqual(loadPanel(store), { open: false, range: "live" });
	const broken = { getItem: () => { throw new Error("blocked"); }, setItem: () => { throw new Error("blocked"); } };
	assert.deepEqual(loadPanel(broken), { open: false, range: "live" });
	savePanel(broken, { open: true, range: "1h" });
});

test("the history popover opens above its anchor, right edges aligned, inside the window, never taller than the room above", () => {
	const view = { width: 1440, height: 900 };
	const want = { width: 720, height: 460 };
	assert.deepEqual(popoverBox({ left: 1300, right: 1400, top: 868 }, view, want), { left: 680, bottom: 40, width: 720, height: 460 });
	assert.equal(popoverBox({ left: 200, right: 300, top: 868 }, view, want).left, 16);
	assert.deepEqual(popoverBox({ left: 600, right: 680, top: 868 }, { width: 700, height: 900 }, want), { left: 16, bottom: 40, width: 668, height: 460 });
	assert.equal(popoverBox({ left: 1300, right: 1400, top: 300 }, view, want).height, 276);
});
