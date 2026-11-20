// Refreshing a list from the machines: every few seconds while one of its
// runs is still going, so it turns done or failed on screen; slowly otherwise.

import type { Run } from "./schedules-view.ts";

const SLOW_MS = 20_000;
const FAST_MS = 3_000;

/** Calls `reload` now, then again every 3 s while `runs()` has one waiting or running, else every 20 s. Returns the stop. */
export function pollRuns(reload: () => Promise<void>, runs: () => Run[]): () => void {
	let last = Date.now();
	void reload();
	const timer = setInterval(() => {
		const going = runs().some((r) => r.status === "running" || r.status === "queued");
		if (!going && Date.now() - last < SLOW_MS) return;
		last = Date.now();
		void reload();
	}, FAST_MS);
	return () => clearInterval(timer);
}
