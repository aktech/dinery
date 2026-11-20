// The Schedules screen's demo data: an in-memory list that behaves like the
// machines' (save, pause, delete, run now), with runs in the demo's sandboxes.

import type { MachineState } from "./dine";
import type { Request, Response } from "./types";
import type { Run, Schedule } from "./schedules-view";

let schedules: Schedule[] | null = null;
let runs: Run[] = [];

function seed(states: MachineState[]) {
	const m = states.find((s) => s.workspaces.some((w) => w.agents.length))?.machine.id ?? "";
	const w = states.flatMap((s) => s.workspaces).find((x) => x.agents.length);
	const agent = w?.agents[0]?.id ?? "";
	const now = Date.now();
	const base = { machine: m, tz: Intl.DateTimeFormat().resolvedOptions().timeZone, paused: false, idle_wait_secs: 3600, created_ms: now - 864e5, updated_ms: now - 864e5, deleted: false, owner: null };
	const sandbox = { kind: "new_sandbox", credentials: null, machine: null, size: null, keep: { kind: "delete" } } as const;
	schedules = [
		{ ...base, id: "demo0001", name: "Morning test run", target: { ...sandbox, repos: ["https://github.com/example/api"], harness: { kind: "claude" }, prompt: "Run the tests and fix what fails." }, when: { kind: "cron", expr: "0 9 * * 1-5" } },
		{ ...base, id: "demo0002", name: "Weekly dependency check", target: { ...sandbox, repos: ["https://github.com/example/api", "https://github.com/example/web"], harness: { kind: "codex" }, prompt: "Check for outdated dependencies and open a summary.", keep: { kind: "last", n: 3 } }, when: { kind: "cron", expr: "0 8 * * 1" }, paused: true },
	];
	runs = [
		{ id: "run00001", schedule: "demo0001", due: Math.floor(now / 1000) - 86400, manual: false, created_ms: now - 864e5, started_ms: now - 864e5, finished_ms: now - 863e5, status: "succeeded", agent, message: "the agent finished", answer: ANSWER, updated_ms: now },
		{ id: "run00003", schedule: "demo0002", due: Math.floor(now / 1000) - 7 * 86400, manual: false, created_ms: now - 7 * 864e5, started_ms: now - 7 * 864e5, finished_ms: now - 7 * 864e5 + 95e3, status: "succeeded", agent: null, message: "the agent finished", output: "  3 packages are out of date: serde 1.0.230 -> 1.0.231, tokio 1.52.0 -> 1.52.1,\n  axum 0.9.1 -> 0.9.2. None has an advisory.", updated_ms: now },
		{ id: "run00002", schedule: "demo0001", due: Math.floor(now / 1000) - 2 * 86400, manual: false, created_ms: now - 2 * 864e5, started_ms: null, finished_ms: now - 2 * 864e5, status: "timed_out", agent, message: "still working after 12 hours", updated_ms: now },
		// Two more weeks of mornings, so the run strip and Run history have something to show.
		...Array.from({ length: 14 }, (_, i): Run => {
			const day = i + 3;
			const at = now - day * 864e5;
			const status = day % 7 === 5 ? "failed" : day % 9 === 4 ? "skipped" : "succeeded";
			const took = 60e3 + ((day * 37e3) % 400e3);
			return { id: `run1${String(day).padStart(4, "0")}`, schedule: "demo0001", due: Math.floor(at / 1000), manual: false, created_ms: at, started_ms: status === "skipped" ? null : at, finished_ms: status === "skipped" ? null : at + took, status, agent: null, message: status === "failed" ? "the agent exited with code 1" : status === "skipped" ? "the last run was still going" : "the agent finished", output: status === "succeeded" ? `All tests passed (${200 + day} of ${200 + day}).` : null, updated_ms: now };
		}),
	];
}

/** A finished run's answer, as an agent writes one. */
const ANSWER = `## Tests

Ran **214** tests: 213 passed, 1 failed. The failure was the flaky retry test in \`queue.rs\`; it slept a fixed 50 ms instead of waiting for the retry.

### What changed

- \`queue.rs\`: the test now waits on the retry's own signal.
- Re-ran the suite three times: all 214 pass each time.

| Suite | Tests | Time |
|---|---:|---:|
| api | 162 | 41 s |
| queue | 52 | 12 s |

\`\`\`rust
retry.done().await;
assert_eq!(queue.len(), 0);
\`\`\`

See the [CI run](https://example.com/ci/1) for the logs.`;

/** The time after `from` that a simple demo schedule fires: a daily clock reading, or never. */
function nextOf(s: Schedule, from: number): number | null {
	if (s.paused) return null;
	if (s.when.kind === "at") return s.when.at > from ? s.when.at : null;
	return from + 3600 * 14;
}

export function demoSchedules(req: Request, states: MachineState[]): Response | null {
	if (!schedules) seed(states);
	const list = schedules!;
	const find = (id: string) => list.find((s) => s.id === id);
	switch (req.op) {
		case "schedule_list": {
			const now = Math.floor(Date.now() / 1000);
			// A demo run started with Run now finishes after a few seconds.
			for (const r of runs) if (r.status === "running" && r.started_ms && Date.now() - r.started_ms > 8000) Object.assign(r, { status: "succeeded", finished_ms: Date.now(), output: "Ran the tests: all pass.", updated_ms: Date.now() });
			return { result: "schedules", schedules: list.filter((s) => !s.deleted), runs, next: Object.fromEntries(list.map((s) => [s.id, nextOf(s, now)])) };
		}
		case "schedule_save": {
			const i = list.findIndex((s) => s.id === req.schedule.id);
			if (i >= 0) list[i] = req.schedule;
			else list.push(req.schedule);
			return { result: "ok" };
		}
		case "schedule_delete":
			schedules = list.filter((s) => s.id !== req.id);
			return { result: "ok" };
		case "schedule_pause": {
			const s = find(req.id);
			if (s) s.paused = req.paused;
			return { result: "ok" };
		}
		case "schedule_run_now": {
			const s = find(req.id);
			if (!s) return { result: "error", message: `no schedule ${req.id}` };
			const now = Date.now();
			runs = [{ id: `run${now}`, schedule: s.id, due: Math.floor(now / 1000), manual: true, created_ms: now, started_ms: now, finished_ms: null, status: "running", agent: null, message: null, updated_ms: now }, ...runs];
			return { result: "ok" };
		}
		default:
			return null;
	}
}
