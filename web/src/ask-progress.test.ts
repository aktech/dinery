import { test } from "node:test";
import assert from "node:assert/strict";
import { begin, decided, end, fail, fromMachine, slowest, type Progress } from "./ask-progress.ts";
import type { Known } from "./intent.ts";
import type { CredInfo } from "./types";

const known: Known = {
	machines: [{ id: "m1", name: "atlas" }],
	repos: ["https://github.com/example-org/widget", "https://github.com/example-org/docs"],
	agents: ["claude", "codex"],
	creds: [{ name: "github", id: "github", env: "GH_TOKEN", hosts: ["api.github.com"], label: "GitHub · alice" } as unknown as CredInfo],
	workflows: [{ id: "triage", name: "Inbox triage" }],
	pages: [{ id: "schedules", name: "Schedules" }],
};

const none: Progress = { steps: [] };

test("a step runs until it ends, with what it found, and records how long it took", () => {
	let p = begin(none, "creds", "Reading your credentials", 1000);
	assert.deepEqual(p.steps.map((s) => [s.key, s.state]), [["creds", "doing"]]);
	p = end(p, "creds", 1250, "12");
	assert.deepEqual(p.steps[0], { key: "creds", label: "Reading your credentials", state: "done", at: 1000, took: 250, detail: "12" });
});

test("a failed step keeps the exact reason", () => {
	const p = fail(begin(none, "ask", "Asking", 0), "ask", 500, "the model sent nothing for 30s");
	assert.equal(p.steps[0].state, "failed");
	assert.equal(p.steps[0].detail, "the model sent nothing for 30s");
});

test("the machine's steps name the model and the machine, and the answer's arrival", () => {
	let p = begin(none, "send", "Sending to atlas", 0);
	p = fromMachine(p, { kind: "asking", model: "anthropic/claude-opus-5-5", machine: "atlas" }, 300);
	assert.deepEqual(p.steps.map((s) => [s.key, s.label, s.state]), [
		["send", "Sending to atlas", "done"],
		["model", "Asking anthropic/claude-opus-5-5 on atlas", "doing"],
	]);
	p = fromMachine(p, { kind: "answering" }, 900);
	assert.equal(p.steps[1].detail, "answering");
	p = fromMachine(p, { kind: "field", name: "kind", value: "start_agent" }, 950);
	assert.deepEqual(p.fields, [["kind", "start_agent"]]);
	// A field said twice keeps its place and takes the last value.
	p = fromMachine(fromMachine(p, { kind: "field", name: "agent", value: "codex" }, 960), { kind: "field", name: "agent", value: "claude" }, 970);
	assert.deepEqual(p.fields, [["kind", "start_agent"], ["agent", "claude"]]);
});

test("the slowest step is the one still running, and how long it has run", () => {
	const p = begin(end(begin(none, "creds", "c", 0), "creds", 10), "model", "m", 100);
	assert.deepEqual(slowest(p, 4100), { key: "model", ms: 4000 });
	assert.equal(slowest(end(p, "model", 200), 4100), null);
});

test("decided fields read as the form will be filled, checked against what exists", () => {
	const fields: [string, unknown][] = [
		["kind", "start_agent"],
		["name", null],
		["prompt", "Review https://github.com/example-org/widget/pull/12"],
		["repos", ["example-org/widget"]],
		["agent", "claude"],
		["model", null],
		["credentials", ["github"]],
		["network", { kind: "unspecified", hosts: [], connector: null }],
		["machine", "atlas"],
		["delegate", null],
	];
	assert.deepEqual(
		decided(fields, known).map((l) => [l.field, l.label, l.value]),
		[
			["kind", "Sets up", "New agent"],
			["prompt", "Task", "Review https://github.com/example-org/widget/pull/12"],
			["repos", "Repository", "example-org/widget"],
			["agent", "Agent", "claude"],
			["credentials", "Credentials", "GitHub · alice"],
			["machine", "Machine", "atlas"],
		],
	);
});

test("names the model gave that do not exist are said, not shown as decided", () => {
	const lines = decided([["kind", "start_agent"], ["repos", ["example-org/gone"]], ["credentials", []]], known);
	assert.deepEqual(lines.map((l) => [l.label, l.value]), [
		["Sets up", "New agent"],
		["Credentials", "none"],
		["Not found", "repository example-org/gone"],
	]);
});

test("schedules say when; nothing to set up says so", () => {
	const s = decided([["kind", "create_schedule"], ["name", "Issue digest"], ["when", { kind: "cron", cron: "0 9 * * *", at: null }]], known);
	assert.deepEqual(s.map((l) => [l.label, l.value]), [
		["Sets up", "New schedule"],
		["Name", "Issue digest"],
		["When", "Every day at 9:00"],
	]);
	assert.deepEqual(decided([["kind", "none"]], known).map((l) => l.value), ["Nothing dine can set up"]);
	assert.deepEqual(decided([], known), []);
});
