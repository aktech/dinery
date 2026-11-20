import { test } from "node:test";
import assert from "node:assert/strict";
import { cards, glance, sandboxRows, watchdogView } from "./usage-view.ts";
import type { HostUsage, WorkspaceInfo } from "./types";

const GB = 1024;

const usage = (over: Partial<HostUsage> = {}): HostUsage => ({
	memory: { used_mib: 9 * GB, cap_mib: 32 * GB, host_total_mib: 64 * GB, host_available_mib: 40 * GB, committed_mib: 40 * GB, limit_mib: 64 * GB },
	cpu: { cores: 16, used_milli: 2500, load_centi: [250, 180, 90], committed: 8, limit: 64 },
	disk: { total_mib: 500 * GB, free_mib: 300 * GB, committed_mib: 60 * GB },
	sandboxes: [],
	...over,
});

test("the sidebar shows memory against dine's cap and CPU against the machine's cores", () => {
	const g = glance(usage());
	assert.equal(g.memory, 9 / 32);
	assert.equal(g.cpu, 2.5 / 16);
	assert.equal(g.label, "16%");
	assert.equal(g.tone, "ok");
	assert.equal(g.title, ["Memory: 9 GB used of 32 GB (dine's cap; the machine has 64 GB)", "Promised to sandboxes: 40 GB, more than the cap", "CPU: 2.5 of 16 cores, load 2.50 1.80 0.90", "Disk: 300 GB free of 500 GB"].join("\n"));
});

test("without a cap the machine's memory is the whole bar", () => {
	const g = glance(usage({ memory: { used_mib: 24 * GB, cap_mib: null, host_total_mib: 64 * GB, host_available_mib: 40 * GB, committed_mib: 8 * GB, limit_mib: 128 * GB } }));
	assert.equal(g.memory, 24 / 64);
	assert.match(g.title, /^Memory: 24 GB used of 64 GB\n/);
	assert.match(g.title, /\nPromised to sandboxes: 8 GB\n/);
});

test("a full machine turns the meter warm, then hot", () => {
	assert.equal(glance(usage({ memory: { ...usage().memory, used_mib: 26 * GB } })).tone, "warm");
	assert.equal(glance(usage({ memory: { ...usage().memory, used_mib: 30 * GB } })).tone, "hot");
	assert.equal(glance(usage({ cpu: { ...usage().cpu, used_milli: 15500 } })).tone, "hot");
});

test("before CPU time has two samples the load average stands in", () => {
	const g = glance(usage({ cpu: { ...usage().cpu, used_milli: null, load_centi: [400, 0, 0] } }));
	assert.equal(g.cpu, 4 / 16);
	assert.equal(g.label, "25%");
});

test("the host page's cards put use, the cap, the machine and what is promised side by side", () => {
	const [memory, cpu, disk] = cards(usage());
	assert.deepEqual(memory, {
		key: "memory",
		title: "Memory",
		value: "9 GB",
		of: "of 32 GB cap",
		fraction: 9 / 32,
		tone: "ok",
		lines: ["Machine: 64 GB, 40 GB free"],
		promised: { text: "Promised to running sandboxes: 40 GB of 64 GB allowed, more than the cap", fraction: 40 / 64, over: true },
	});
	assert.deepEqual([cpu.value, cpu.of, cpu.lines], ["2.5", "of 16 cores", ["Load 2.50, 1.80, 0.90"]]);
	assert.deepEqual(cpu.promised, { text: "Promised to running sandboxes: 8 CPUs of 64 allowed", fraction: 8 / 64, over: false });
	assert.deepEqual([disk.value, disk.of, disk.fraction, disk.lines], ["200 GB", "used of 500 GB", 200 / 500, ["300 GB free for sandboxes", "Sandbox disks are sized 60 GB in all; they only take what they write"]]);
});

const held = (workspace: string, reserved: number, used: number | null, limit: number, state: "running" | "stopped" = "running") => ({
	workspace,
	state,
	memory_mib: used,
	cpu_milli: null,
	size: { cpus: 2, memory_mib: limit - 256, disk_mib: null },
	reserved: { reserved_mib: reserved, used_mib: used, limit_mib: limit },
});

test("on a machine that says what sandboxes hold, memory reads as reserved against what sandboxes may hold, with their real use", () => {
	const u = usage({
		memory: { used_mib: 31 * GB, cap_mib: 62 * GB, host_total_mib: 64 * GB, host_available_mib: 30 * GB, committed_mib: 48 * GB, limit_mib: 58 * GB, reserved_mib: 54 * GB, sandboxes_used_mib: 29 * GB },
		sandboxes: [held("a", 30 * GB, 20 * GB, 32 * GB), held("b", 24 * GB, 9 * GB, 24 * GB), held("p", 0, null, 4 * GB, "stopped")],
	});
	const [memory] = cards(u);
	assert.equal(memory.value, "54 GB");
	assert.equal(memory.of, "reserved of 58 GB for sandboxes");
	assert.equal(memory.fraction, 54 / 58);
	assert.equal(memory.tone, "hot");
	assert.deepEqual(memory.lines, ["Sandboxes use 29 GB; 2 running, 1 stopped", "Machine: 64 GB, 30 GB free"]);
	assert.equal(memory.promised, undefined, "reserved replaces the full sizes promised");
	assert.equal(memory.hover, "Sandboxes may hold 58 GB: dine's cap of 62 GB (the machine has 64 GB) less a reserve for dined and the host. A new sandbox starts only when its size fits in what is left.");
});

test("the sidebar says what sandboxes hold, and a machine with no room for another sandbox reads hot", () => {
	const u = usage({
		memory: { used_mib: 9 * GB, cap_mib: 32 * GB, host_total_mib: 64 * GB, host_available_mib: 40 * GB, committed_mib: 40 * GB, limit_mib: 28 * GB, reserved_mib: 27 * GB, sandboxes_used_mib: 8 * GB },
		sandboxes: [held("a", 27 * GB, 8 * GB, 28 * GB)],
	});
	const g = glance(u);
	assert.equal(g.tone, "hot");
	assert.deepEqual(g.title.split("\n").slice(0, 2), ["Memory: 9 GB used of 32 GB (dine's cap; the machine has 64 GB)", "Held by sandboxes: 27 GB of 28 GB they may hold, 8 GB in use"]);
});

const info = (id: string, name: string) => ({ id, name }) as WorkspaceInfo;

test("each sandbox shows its use against its own size, in the machine's order", () => {
	const u = usage({
		sandboxes: [
			{ workspace: "busy0000", state: "running", memory_mib: 3 * GB, cpu_milli: 1375, size: { cpus: 2, memory_mib: 4 * GB, disk_mib: 20 * GB } },
			{ workspace: "parked00", state: "stopped", memory_mib: null, cpu_milli: null, size: { cpus: 4, memory_mib: 8 * GB, disk_mib: null } },
			{ workspace: "gone0000", state: "running", memory_mib: null, cpu_milli: null, size: { cpus: 1, memory_mib: 1 * GB, disk_mib: null } },
		],
	});
	const rows = sandboxRows(u, [info("busy0000", "web"), info("parked00", "api")]);
	assert.deepEqual(
		rows.map((r) => [r.id, r.name, r.memory, r.cpu, r.size]),
		[
			["busy0000", "web", { text: "3 GB of 4 GB", fraction: 0.75, tone: "warm" }, { text: "1.4 of 2 cores", fraction: 1.375 / 2, tone: "ok" }, "2 CPUs, 4 GB, 20 GB disk"],
			["parked00", "api", null, null, "4 CPUs, 8 GB"],
			["gone0000", "gone0000", null, null, "1 CPU, 1 GB"],
		],
	);
	assert.deepEqual(
		rows.map((r) => r.note),
		[null, "Stopped", "Not measured yet"],
	);
});

test("on a machine that says what sandboxes hold, every sandbox lists with what it holds, the heaviest first, and its state", () => {
	const NOW = 1_800_000_000_000;
	const paused = { ...held("park", 0, null, 4 * GB, "stopped"), paused: { at_ms: NOW, why: "memory" as const } };
	const u = usage({ sandboxes: [held("idle", 4 * GB, 1 * GB, 8 * GB), paused, held("busy", 7 * GB, 5 * GB, 8 * GB), held("chrome", 2 * GB, 1 * GB, 4 * GB)] });
	const ws = [
		{ ...info("idle", "docs"), projects: ["docs"], pausable: true },
		{ ...info("busy", "api"), projects: ["api", "web"] },
		{ ...info("chrome", "chrome"), projects: [], signin: "Work" },
	];
	const rows = sandboxRows(u, ws, NOW);
	assert.deepEqual(
		rows.map((r) => [r.name, r.held, r.memory?.text ?? null, r.state]),
		[
			["api, web", "7 GB reserved", "5 GB of 8 GB", "Running"],
			["docs", "4 GB reserved", "1 GB of 8 GB", "Running, idle"],
			["Sign-in: Work", "2 GB reserved", "1 GB of 4 GB", "Running"],
			["park", "Holds nothing", null, "Paused to free memory"],
		],
	);
	assert.equal(rows[3].note, null, "the state says why it has no meter");
});

test("the host page says what the watchdog found and did; a quiet one says all is well", () => {
	const w = { last_pass_ms: 100_000, passes: 240, repairs: 2, recoveries: 3, stalls: 1, oom_kills: 4, problems: [] as string[] };
	assert.deepEqual(watchdogView(usage({ watchdog: w }), 110_000), {
		title: "Watchdog",
		lines: ["Last check 10 s ago, 240 since dined started", "3 agents started again, 1 stall, 4 out-of-memory kills, 2 repairs"],
		problems: [],
	});
	const bad = watchdogView(usage({ watchdog: { ...w, recoveries: 0, stalls: 0, oom_kills: 0, repairs: 0, problems: ["ab12cd34: stalled for 11 minutes"] } }), 100_000);
	assert.deepEqual(bad?.lines, ["Last check just now, 240 since dined started", "Nothing needed doing"]);
	assert.deepEqual(bad?.problems, ["ab12cd34: stalled for 11 minutes"]);
	assert.equal(watchdogView(usage(), 0), null, "an older machine has none");
});

test("memory getting tight warns on the card and the sidebar, and pressure reads hot whatever the numbers", () => {
	const memory = { used_mib: 9 * GB, cap_mib: 32 * GB, host_total_mib: 64 * GB, host_available_mib: 40 * GB, committed_mib: 40 * GB, limit_mib: 28 * GB, reserved_mib: 6 * GB, sandboxes_used_mib: 5 * GB };
	const at = (pressure: "ok" | "tight" | "high") => usage({ memory: { ...memory, pressure }, sandboxes: [held("a", 6 * GB, 5 * GB, 8 * GB)] });
	assert.equal(cards(at("ok"))[0].tone, "ok");
	assert.equal(cards(at("ok"))[0].warning, undefined);
	const tight = cards(at("tight"))[0];
	assert.equal(tight.tone, "warm");
	assert.equal(tight.warning, "Memory is getting tight: idle sandboxes give back their page cache now.");
	const high = cards(at("high"))[0];
	assert.equal(high.tone, "hot");
	assert.equal(high.warning, "Under memory pressure: no sandbox starts until it eases, and idle sandboxes are paused (their work is saved first).");
	const g = glance(at("high"));
	assert.equal(g.tone, "hot");
	assert.ok(g.title.includes("Under memory pressure"), g.title);
});
