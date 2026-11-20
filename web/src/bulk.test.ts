import { test } from "node:test";
import assert from "node:assert/strict";
import { deleteBrief, may, plan, runLimited, summary } from "./bulk.ts";
import { rowKey } from "./selection.ts";
import type { Row } from "./model.ts";
import type { AgentInfo, WorkspaceInfo } from "./types.ts";

const policy = { network: { allowlist: false, allow: [], deny: [] }, credentials: [], mounts: [], cpus: 1, memory_mib: 512 };

function sandbox(id: string, agents: Partial<AgentInfo>[], state: WorkspaceInfo["state"] = "running", machine = "m"): Row[] {
	const as: AgentInfo[] = agents.map((a, i) => ({ id: `${id}:${i}`, harness: { kind: "claude" as const }, prompt: null, status: { state: "idle" as const }, ...a }));
	const w: WorkspaceInfo = { id, name: id, state, detail: null, projects: [id], agents: as, ports: [], browser_port: null, policy };
	return as.map((agent) => ({ machine: { id: machine, name: machine === "m" ? "machine-b" : "machine-c", relay: "r" }, workspace: w, agent }));
}

const online = () => "online" as const;
const anyone = () => null;

test("deleting several agents of one sandbox deletes that sandbox once, covering all of them", () => {
	const [a, b] = sandbox("api", [{}, {}]);
	const [c] = sandbox("web", [{}]);
	const p = plan([a, b, c], "remove", online, anyone);
	assert.deepEqual(
		p.targets.map((t) => [t.row.workspace.id, t.rows]),
		[
			["api", [rowKey(a), rowKey(b)]],
			["web", [rowKey(c)]],
		],
	);
	assert.deepEqual(p.skipped, []);
});

test("the same sandbox id on two machines is two sandboxes", () => {
	const [a] = sandbox("api", [{}], "running", "m");
	const [b] = sandbox("api", [{}], "running", "n");
	assert.equal(plan([a, b], "stop", online, anyone).targets.length, 2);
});

test("rows an action does not apply to are skipped with the reason, not sent", () => {
	const [live] = sandbox("api", [{ status: { state: "working" } }]);
	const [done] = sandbox("web", [{ status: { state: "exited", code: 0 } }]);
	const [off] = sandbox("docs", [{}], "stopped");
	const [away] = sandbox("infra", [{}], "running", "n");
	const linkOf = (m: string) => (m === "n" ? ("offline" as const) : ("online" as const));
	const p = plan([live, done, off, away], "stop_agent", linkOf, anyone);
	assert.deepEqual(
		p.targets.map((t) => t.row.workspace.id),
		["api"],
	);
	assert.deepEqual(
		p.skipped.map((s) => [s.row.workspace.id, s.reason]),
		[
			["web", "The agent is not running."],
			["docs", "The sandbox is not running."],
			["infra", "Cannot reach machine-c. Try again when it is back."],
		],
	);
});

test("a viewer may act on nothing; a member only on sandboxes they started", () => {
	const [mine] = sandbox("api", [{ started_by: "alice@example.com" }]);
	const [theirs] = sandbox("web", [{ started_by: "bob@example.com" }]);
	assert.equal(may(mine, undefined), null);
	assert.equal(may(theirs, { email: null, role: "owner" }), null);
	assert.equal(may(mine, { email: "alice@example.com", role: "member" }), null);
	assert.match(may(theirs, { email: "alice@example.com", role: "member" })!, /someone else/);
	assert.match(may(mine, { email: "alice@example.com", role: "viewer" })!, /Viewer/);
	const p = plan([mine, theirs], "remove", online, (r) => may(r, { email: "alice@example.com", role: "member" }));
	assert.deepEqual(
		[p.targets.map((t) => t.row.workspace.id), p.skipped.map((s) => s.row.workspace.id)],
		[["api"], ["web"]],
	);
});

test("runs at most `limit` at a time and keeps each result in its item's place", async () => {
	let running = 0;
	let peak = 0;
	const out = await runLimited([30, 10, 20, 5, 1], 2, async (ms) => {
		running++;
		peak = Math.max(peak, running);
		await new Promise((r) => setTimeout(r, ms));
		running--;
		return ms * 2;
	});
	assert.equal(peak, 2);
	assert.deepEqual(out, [60, 20, 40, 10, 2]);
});

test("the summary counts what went through and what failed, and failures stay selected", () => {
	const rs = [...sandbox("api", [{}, {}]), ...sandbox("web", [{}]), ...sandbox("docs", [{}])];
	const p = plan(rs, "remove", online, anyone);
	const s = summary("remove", [
		{ target: p.targets[0], ok: true },
		{ target: p.targets[1], ok: false, error: "disk busy" },
		{ target: p.targets[2], ok: true },
	]);
	assert.equal(s.text, "Deleted 2, 1 failed: web: disk busy");
	assert.equal(s.tone, "bad");
	assert.deepEqual(s.keep, [rowKey(rs[2])]);
	const all = summary("stop_agent", [{ target: p.targets[0], ok: true }]);
	assert.deepEqual([all.text, all.tone, all.keep], ["Stopped 1 agent", "ok", []]);
	assert.equal(summary("stop", [{ target: p.targets[0], ok: false, error: "x" }, { target: p.targets[1], ok: false, error: "y" }]).text, "2 failed: api: x");
});

test("the delete brief names each sandbox, what works in it now, and agents and shells ended that were not selected", () => {
	const [a, b, shell] = sandbox("api", [{ status: { state: "working" } }, {}, { harness: { kind: "command", line: "bash -l" } }]);
	const [c] = sandbox("web", [{}], "stopped");
	const p = plan([a, c], "remove", online, anyone);
	const brief = deleteBrief(p.targets, new Set([rowKey(a), rowKey(c)]));
	assert.deepEqual(
		brief.map((x) => [x.name, x.machine, x.working, x.agents, x.unselected, x.shells]),
		[
			["api", "machine-b", true, 2, 1, 1],
			["web", "machine-b", false, 1, 0, 0],
		],
	);
	void b;
	void shell;
});

test("an agent of a stopped or failed sandbox is not working now, whatever it last said", () => {
	for (const state of ["stopped", "failed"] as const) {
		const [a] = sandbox("api", [{ status: { state: "working" } }], state);
		const brief = deleteBrief(plan([a], "remove", online, anyone).targets, new Set([rowKey(a)]));
		assert.equal(brief[0].working, false, state);
	}
});
