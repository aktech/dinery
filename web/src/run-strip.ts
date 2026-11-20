// A job's latest runs read at a glance: one small cell per run, oldest
// first, coloured by how it went, and the same runs as a paged list.

import { lastResult, runDuration, showTime, type Run } from "./schedules-view.ts";

/** The cell of a run: green done, red failed or timed out, blue waiting or running, grey skipped. */
export function cellClass(r: Run): string {
	return `run-cell is-${lastResult([r]).tone}`;
}

/** The newest `n` of `runs` (newest first), oldest first, as the strip draws them. */
export function stripRuns(runs: Run[], n: number): Run[] {
	return runs.slice(0, n).reverse();
}

const WORDS = { good: "succeeded", bad: "failed", live: "running", quiet: "skipped" } as const;

/** "Last 12 runs: 10 succeeded, 1 failed, 1 running": what the strip shows, for a screen reader. */
export function stripSummary(runs: Run[]): string {
	if (!runs.length) return "No runs yet";
	const count = new Map<string, number>();
	for (const r of runs) {
		const w = WORDS[lastResult([r]).tone];
		count.set(w, (count.get(w) ?? 0) + 1);
	}
	if (runs.length === 1) return `Last run: ${[...count.keys()][0]}`;
	const parts = Object.values(WORDS).flatMap((w) => (count.has(w) ? [`${count.get(w)} ${w}`] : []));
	return `Last ${runs.length} runs: ${parts.join(", ")}`;
}

/** When the run started (or was due), on `zone`'s clock. */
export function runAt(r: Run): number {
	return Math.floor((r.started_ms ?? r.created_ms) / 1000) || r.due;
}

/** "Today 09:00 · 4 min 12 s · Done": a cell's tooltip. */
export function cellTip(r: Run, zone: string, now: number): string {
	return [showTime(runAt(r), zone, now), runDuration(r), lastResult([r]).text].filter(Boolean).join(" · ");
}

export const PAGE = 10;

/** Page `page` of `runs` (newest first), clamped to the pages there are. */
export function historyPage(runs: Run[], page: number): { rows: Run[]; page: number; pages: number } {
	const pages = Math.max(1, Math.ceil(runs.length / PAGE));
	const p = Math.min(Math.max(0, page), pages - 1);
	return { rows: runs.slice(p * PAGE, (p + 1) * PAGE), page: p, pages };
}

/** "8 of 12 passed": how many of the newest `n` runs (newest first) succeeded. */
export function passedLine(runs: Run[], n: number): string {
	const recent = runs.slice(0, n);
	if (!recent.length) return "No runs yet";
	return `${recent.filter((r) => r.status === "succeeded").length} of ${recent.length} passed`;
}
