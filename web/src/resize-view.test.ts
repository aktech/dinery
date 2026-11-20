import { test } from "node:test";
import assert from "node:assert/strict";
import { changes, marks, more, note, oomHint, oomNotice, presets, size, slider, verdict } from "./resize-view.ts";
import type { ResizePlan } from "./types";

const plan = (over: Partial<ResizePlan> = {}): ResizePlan => ({
	current: { cpus: 2, memory_mib: 2048, disk_mib: 4096 },
	target: { cpus: 2, memory_mib: 2048, disk_mib: 4096 },
	how: "unchanged",
	why: null,
	refused: null,
	warnings: [],
	capacity: { cpus: 12, memory_mib: 16384, memory_free_mib: 9000, memory_limit_mib: 16384, cpus_limit: 12, disk_free_mib: 20480, others: 2, others_cpus: 4, others_memory_mib: 6144 },
	min: { cpus: 1, memory_mib: 1024, disk_mib: 4096 },
	max: { cpus: 12, memory_mib: 10240, disk_mib: 24576 },
	memory_used_mib: 700,
	live_max: { cpus: 12, memory_mib: 16384, disk_mib: null },
	...over,
});

test("sizes read like the machine's own words", () => {
	assert.equal(size(512), "512 MB");
	assert.equal(size(2048), "2 GB");
	assert.equal(size(1536), "1.5 GB");
	assert.equal(size(24576), "24 GB");
	assert.equal(size(1792), "1.75 GB", "a slider step is shown exactly");
	assert.equal(size(29871), "29.2 GB");
});

test("sliders run from what the sandbox can take to what the machine has room for, in whole steps", () => {
	const p = plan({ max: { cpus: 12, memory_mib: 10100, disk_mib: 24700 } });
	assert.deepEqual(slider(p, "cpus"), { min: 1, max: 12, step: 1 });
	// 10100 MB of room is 9984 in whole 256 MB steps above 1 GB.
	assert.deepEqual(slider(p, "memory"), { min: 1024, max: 9984, step: 256 });
	assert.deepEqual(slider(p, "disk"), { min: 4096, max: 24576, step: 1024 });
	assert.equal(slider(plan({ current: { cpus: 2, memory_mib: 2048, disk_mib: null }, min: { cpus: 1, memory_mib: 256, disk_mib: null }, max: { cpus: 12, memory_mib: 10240, disk_mib: null } }), "disk"), null, "no disk size on gVisor");
});

test("the track marks what is in use and where a change starts to restart, when they fall on it", () => {
	const s = slider(plan(), "memory")!;
	assert.deepEqual(marks(plan(), "memory", s), { used: null, restart: null }, "700 MB in use sits below the 1 GB minimum");
	const old = plan({ memory_used_mib: 1340, live_max: { cpus: 2, memory_mib: 2048, disk_mib: null } });
	assert.deepEqual(marks(old, "memory", s), { used: 1340, restart: 2048 });
	assert.deepEqual(marks(old, "cpus", slider(old, "cpus")!), { used: null, restart: 2 });
	assert.deepEqual(marks(old, "disk", slider(old, "disk")!), { used: null, restart: null }, "a disk grows live");
	assert.equal(marks(plan({ live_max: null }), "cpus", slider(plan(), "cpus")!).restart, null, "a stopped sandbox restarts for nothing");
	assert.equal(marks(plan({ live_max: { cpus: 12, memory_mib: 10240, disk_mib: null } }), "memory", s).restart, null, "live reaches the slider's end");
});

test("preset chips are round sizes the slider can reach", () => {
	assert.deepEqual(presets("memory", { min: 1024, max: 9984, step: 256 }), [2048, 4096, 8192]);
	assert.deepEqual(presets("memory", { min: 256, max: 57344, step: 256 }), [2048, 4096, 8192, 16384, 32768]);
	assert.deepEqual(presets("cpus", { min: 1, max: 12, step: 1 }), [1, 2, 4, 8]);
	assert.deepEqual(presets("disk", { min: 10240, max: 71680, step: 1024 }), [16384, 32768, 65536], "a disk only offers sizes above its own");
	assert.deepEqual(presets("cpus", { min: 1, max: 1, step: 1 }), [1]);
});

test("each size carries one short line about the machine", () => {
	assert.equal(note("memory", plan(), "lab"), "700 MB in use · 8.8 GB free on lab");
	assert.equal(note("memory", plan({ memory_used_mib: null }), "lab"), "8.8 GB free on lab");
	assert.equal(note("cpus", plan(), "lab"), "lab has 12 CPUs");
	assert.equal(note("disk", plan(), "lab"), "Grows only · 20 GB free on lab");
});

test("the rest of the machine's room is behind the info button", () => {
	const p = plan({ capacity: { ...plan().capacity, memory_limit_mib: 32768, cpus_limit: 48 }, live_max: { cpus: 2, memory_mib: 2048, disk_mib: null } });
	assert.deepEqual(more("cpus", p, "lab"), ["lab has 12 CPUs and may promise up to 48 to its sandboxes.", "2 other sandboxes hold 4.", "Past 2 the sandbox restarts once; the agents resume."]);
	assert.deepEqual(more("memory", p, "lab"), ["lab has 16 GB and can back up to 32 GB for its sandboxes.", "2 other sandboxes hold 6 GB.", "Past 2 GB the sandbox restarts once; the agents resume."]);
	const alone = plan({ capacity: { ...plan().capacity, others: 1, others_cpus: 2 } });
	assert.deepEqual(more("cpus", alone, "lab"), ["lab has 12 CPUs and may promise up to 12 to its sandboxes.", "1 other sandbox holds 2."]);
	assert.deepEqual(more("disk", plan(), "lab"), []);
});

test("only what moved is sent", () => {
	assert.deepEqual(changes(plan().current, { cpus: 4, memory_mib: 2048, disk_mib: 4096 }), { cpus: 4, memory_mib: null, disk_mib: null });
	assert.deepEqual(changes(plan().current, plan().current), { cpus: null, memory_mib: null, disk_mib: null });
});

test("the footer says in one line what Resize will do", () => {
	assert.deepEqual(verdict(plan({ how: "live" })), { tone: "live", text: "Applies live; the agents keep running.", action: "Resize" });
	assert.deepEqual(verdict(plan({ how: "restart", why: "It booted with room for 2 CPUs and 2 GB." })), { tone: "restart", text: "Restarts the sandbox once; the agents resume.", action: "Resize" });
	assert.deepEqual(verdict(plan({ how: "next_start" })), { tone: "next", text: "Applies when the sandbox next starts.", action: "Save" });
	assert.deepEqual(verdict(plan()), { tone: "none", text: "Pick a new size.", action: null });
	assert.deepEqual(verdict(plan({ how: "live", refused: "lab has 12 CPUs; pick 1 to 12." })), { tone: "refused", text: "lab has 12 CPUs; pick 1 to 12.", action: null });
});

test("a kill for memory (exit 137) offers a bigger sandbox; other exits do not", () => {
	const hint = oomHint(137, 1024);
	assert.ok(hint);
	assert.match(hint.title, /ran out of memory/);
	assert.equal(hint.suggestMib, 4096);
	assert.equal(oomHint(137, 4096)?.suggestMib, 8192);
	assert.equal(oomHint(1, 1024), null);
	assert.equal(oomHint(0, 1024), null);
});

test("a recent out-of-memory kill is told on the agent page, with what dine grew it to; an old one is not", () => {
	const oom = { at_ms: 1_000_000, process: "rustc", memory_mib: 4096 };
	const n = oomNotice(oom, 4096, 1_000_000 + 60_000);
	assert.deepEqual(n, { title: "The kernel killed rustc for running out of memory", detail: "1 minute ago. The sandbox has 4 GB. Give it more, or have the agent use less (fewer parallel build jobs)." });
	const grown = oomNotice({ ...oom, grown_to_mib: 8192 }, 8192, 1_000_000 + 1000);
	assert.equal(grown?.detail, "Just now. dine grew the sandbox from 4 GB to 8 GB.");
	assert.equal(oomNotice(oom, 4096, 1_000_000 + 31 * 60_000), null);
	assert.equal(oomNotice(undefined, 4096, 0), null);
});
