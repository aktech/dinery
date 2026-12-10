import { test } from "node:test";
import assert from "node:assert/strict";
import { agentNotices, askedLine, shown, summaryLine } from "./notices.ts";
import type { AgentInfo, WorkspaceInfo } from "./types";

const NOW = 10_000_000;

function agent(over: Partial<AgentInfo> = {}): AgentInfo {
	return { id: "ab12cd34", harness: { kind: "claude" }, prompt: null, status: { state: "idle" }, ...over } as AgentInfo;
}

function workspace(over: Partial<WorkspaceInfo> = {}): WorkspaceInfo {
	return { id: "ab12cd34", policy: { memory_mib: 4096 }, ...over } as unknown as WorkspaceInfo;
}

const oom = { at_ms: NOW - 120_000, process: "link", memory_mib: 4096 };

test("each warning is one notice, newest first", () => {
	const n = agentNotices(agent({ unpushed: "2 finished branches not pushed: cb-s45a, connectors-broker", unpushed_at: NOW - 60_000, stalled_since: NOW - 30_000 }), workspace({ oom }), NOW);
	assert.deepEqual(
		n.map((x) => x.kind),
		["stalled", "unpushed", "oom"],
	);
	assert.equal(new Set(n.map((x) => x.key)).size, 3);
});

test("the out-of-memory notice says in plain words what happened and offers more memory", () => {
	const [n] = agentNotices(agent(), workspace({ oom }), NOW);
	assert.equal(n.action, "more_memory");
	assert.match(n.text, /ran out of memory/);
	assert.match(n.text, /link/);
	assert.match(n.text, /4 GB/);
	assert.doesNotMatch(n.text, /kernel/);
});

test("an old out-of-memory kill and an exited agent's warnings are not shown", () => {
	assert.deepEqual(agentNotices(agent(), workspace({ oom: { ...oom, at_ms: NOW - 31 * 60_000 } }), NOW), []);
	assert.deepEqual(agentNotices(agent({ status: { state: "exited", code: 1 }, unpushed: "1 finished branch not pushed: x", unpushed_at: 1 }), workspace(), NOW), []);
});

test("a dismissed notice stays dismissed until its finding changes", () => {
	const before = agentNotices(agent({ unpushed: "1 finished branch not pushed: cb-s45a", unpushed_at: 5 }), workspace({ oom }), NOW);
	const dismissed = new Set([before[0].key, before[1].key]);
	assert.deepEqual(shown(before, dismissed), []);
	// The same findings on the next refresh: still hidden.
	const same = agentNotices(agent({ unpushed: "1 finished branch not pushed: cb-s45a", unpushed_at: 5 }), workspace({ oom }), NOW + 1000);
	assert.deepEqual(shown(same, dismissed), []);
	// A new branch, and a new kill: both shown again.
	const next = agentNotices(agent({ unpushed: "2 finished branches not pushed: cb-s45a, more", unpushed_at: 9 }), workspace({ oom: { ...oom, at_ms: NOW - 1000 } }), NOW);
	assert.equal(shown(next, dismissed).length, 2);
});

test("the collapsed bar names the newest and counts the rest", () => {
	const n = agentNotices(agent({ unpushed: "1 finished branch not pushed: x", unpushed_at: NOW - 60_000 }), workspace({ oom }), NOW);
	assert.equal(summaryLine(n), "+1 more");
	assert.equal(summaryLine(n.slice(0, 1)), null);
});

test("after Ask it to push, the notice says how far the request got", () => {
	const at = NOW - 5_000;
	assert.match(askedLine({ id: 3, text: "", from: "owner", queued_ms: at }), /waits until the agent is ready/);
	assert.match(askedLine({ id: 3, text: "", from: "owner", queued_ms: at, delivered_ms: at + 1 }), /typed it in/);
	assert.match(askedLine({ id: 3, text: "", from: "owner", queued_ms: at, delivered_ms: at + 1, read_ms: at + 2 }), /working on it/);
	assert.match(askedLine(null), /Could not/);
});

test("a turn cut short is a notice that says why and offers to ask it to continue, with the words it would send", () => {
	const cut_short = { why: "it ended on an error: API Error: 401", prompt: "Continue from where you stopped. Your last turn ended on an error.", at_ms: NOW - 5_000 };
	const [n] = agentNotices(agent({ cut_short }), workspace(), NOW);
	assert.equal(n.kind, "cut_short");
	assert.equal(n.title, "Cut short");
	assert.equal(n.text, "It ended on an error: API Error: 401. It waits for you; dine sends nothing on its own.");
	assert.equal(n.action, "ask_continue");
	assert.equal(n.prompt, cut_short.prompt);
	assert.equal(n.key, `cut_short:${cut_short.at_ms}`);
	assert.deepEqual(agentNotices(agent({ cut_short, status: { state: "working" } }), workspace(), NOW), []);
});

test("a stalled agent's notice says why and offers Interrupt, which types no prompt", () => {
	const why = "no progress for 12 minutes; tool `sleep 600` running";
	const [n] = agentNotices(agent({ status: { state: "working" }, stalled_since: NOW - 720_000, stalled_why: why }), workspace(), NOW);
	assert.equal(n.kind, "stalled");
	assert.equal(n.action, "interrupt");
	assert.equal(n.prompt, undefined);
	assert.match(n.text, /^No progress for 12 minutes; tool `sleep 600` running\./);
	assert.doesNotMatch(n.text, /restarts/);
});
