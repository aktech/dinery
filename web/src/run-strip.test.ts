import { test } from "node:test";
import assert from "node:assert/strict";
import { cellClass, cellTip, historyPage, passedLine, stripRuns, stripSummary } from "./run-strip.ts";
import type { Run, RunStatus } from "./schedules-view.ts";

const run = (o: Partial<Run>): Run => ({ id: "r", schedule: "s", due: 0, manual: false, created_ms: 0, started_ms: null, finished_ms: null, status: "succeeded", agent: null, message: null, updated_ms: 0, ...o });
const of = (...s: RunStatus[]) => s.map((status, i) => run({ id: `r${i}`, status }));

test("each outcome colours its cell: done green, failed or timed out red, going blue, else grey", () => {
	const want: Record<RunStatus, string> = { succeeded: "good", failed: "bad", timed_out: "bad", running: "live", queued: "live", skipped: "quiet" };
	for (const [status, tone] of Object.entries(want)) assert.equal(cellClass(run({ status: status as RunStatus })), `run-cell is-${tone}`, status);
});

test("the strip says how its runs went, in words, counting failures and timeouts together", () => {
	assert.equal(stripSummary(of(...Array(10).fill("succeeded"), "failed", "running")), "Last 12 runs: 10 succeeded, 1 failed, 1 running");
	assert.equal(stripSummary(of("timed_out", "failed", "skipped", "queued")), "Last 4 runs: 2 failed, 1 running, 1 skipped");
	assert.equal(stripSummary(of("succeeded")), "Last run: succeeded");
	assert.equal(stripSummary([]), "No runs yet");
});

test("the strip shows the newest runs it fits, oldest on the left", () => {
	const newestFirst = Array.from({ length: 15 }, (_, i) => run({ id: `r${15 - i}`, created_ms: 15 - i }));
	assert.deepEqual(stripRuns(newestFirst, 12).map((r) => r.id), ["r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"]);
	assert.deepEqual(stripRuns(newestFirst.slice(13), 12).map((r) => r.id), ["r1", "r2"]);
});

test("a cell's tip says when the run was, how long it took and how it went", () => {
	const now = Date.UTC(2026, 10, 24, 12) / 1000;
	const start = Date.UTC(2026, 10, 24, 9) * 1;
	assert.equal(cellTip(run({ started_ms: start, created_ms: start, finished_ms: start + 252e3 }), "UTC", now), "Today 09:00 · 4 min 12 s · Done");
	assert.equal(cellTip(run({ status: "running", started_ms: start, created_ms: start }), "UTC", now), "Today 09:00 · Running");
	assert.equal(cellTip(run({ status: "failed", message: "no such repository", started_ms: start, created_ms: start, finished_ms: start + 5e3 }), "UTC", now), "Today 09:00 · 5 s · Failed: no such repository");
});

test("run history pages ten at a time, newest first, and keeps a page in range", () => {
	const runs = Array.from({ length: 23 }, (_, i) => run({ id: `r${i}` }));
	assert.deepEqual(historyPage(runs, 0), { rows: runs.slice(0, 10), page: 0, pages: 3 });
	assert.deepEqual(historyPage(runs, 2).rows.map((r) => r.id), ["r20", "r21", "r22"]);
	assert.equal(historyPage(runs, 9).page, 2);
	assert.deepEqual(historyPage([], 0), { rows: [], page: 0, pages: 1 });
});

test("a schedule's recent runs say how many of them passed", () => {
	const runs = [run({ status: "succeeded" }), run({ status: "failed" }), run({ status: "succeeded" }), run({ status: "skipped" })];
	assert.equal(passedLine(runs, 12), "2 of 4 passed");
	assert.equal(passedLine(runs, 2), "1 of 2 passed");
	assert.equal(passedLine([], 12), "No runs yet");
});
