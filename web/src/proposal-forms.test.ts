// Every action the command bar proposes goes to its own form, filled with
// everything the sentence said and nothing it did not. The replies here are
// a local model's own, recorded (crates/dine/tests/fixtures).
import { test } from "node:test";
import assert from "node:assert/strict";
import { connectorHosts, proposalOf, type Known } from "./intent.ts";
import { formOf, handOff, scheduleDraft, takeHandOff, whenText, workflowDraft } from "./proposal-forms.ts";
import type { CredInfo } from "./types";
import agentReply from "../../crates/dine/tests/fixtures/propose-local-reply.json" with { type: "json" };
import workflowReply from "../../crates/dine/tests/fixtures/propose-local-workflow-reply.json" with { type: "json" };
import scheduleReply from "../../crates/dine/tests/fixtures/propose-local-schedule-reply.json" with { type: "json" };

const known: Known = {
	machines: [{ id: "m1", name: "pico" }],
	repos: ["https://github.com/example/svc-1", "https://github.com/example/app"],
	agents: ["claude", "pi", "codex"],
	creds: [{ name: "claude", env: "CLAUDE_CODE_OAUTH_TOKEN", hosts: ["api.anthropic.com"] } as CredInfo, { name: "google-alice", id: "google-alice", env: "GOOGLE_WORKSPACE_CLI_TOKEN", hosts: ["gmail.googleapis.com"] } as CredInfo],
	workflows: [{ id: "inbox-triage", name: "Inbox triage" }],
	pages: [{ id: "schedules", name: "Schedules" }],
};
const reply = (r: { choices: { message: { content: string } }[] }) => proposalOf(JSON.parse(r.choices[0].message.content), known);
const google = { allowlist: true, allow: connectorHosts("google"), deny: [] };

test("start an agent: New agent, with the task, the Google account and Google APIs only", () => {
	const p = reply(agentReply);
	assert.deepEqual(formOf(p), { name: "new" });
	assert.equal(p.fill.prompt, "triage my inbox");
	assert.deepEqual(p.fill.credentials, ["google-alice"]);
	assert.deepEqual(p.fill.network, google);
});

test("create a workflow that triages my inbox every morning using only Google services: the workflow editor, filled, then its schedule", () => {
	const p = reply(workflowReply);
	assert.equal(p.kind, "create_workflow");
	assert.deepEqual(formOf(p), { name: "workflow-new" });
	const d = workflowDraft(p);
	assert.equal(d.name, "Inbox triage");
	assert.match(d.prompt, /^[Tt]riage my inbox$/);
	assert.deepEqual(d.credentials, ["google-alice"]);
	assert.deepEqual(d.network, google);
	// The time goes to New schedule once the workflow is saved.
	assert.deepEqual(p.fill.when, { kind: "cron", expr: "0 9 * * *" });
	const s = scheduleDraft({ ...p, fill: { ...p.fill, from: "inbox-triage" } });
	assert.equal(s.def, "inbox-triage");
	assert.deepEqual(s.when, { kind: "cron", expr: "0 9 * * *" });
	assert.equal(s.name, "Inbox triage");
});

test("a schedule: New schedule, with its name, task, repository, agent and time", () => {
	const p = reply(scheduleReply);
	assert.deepEqual(formOf(p), { name: "schedule-new" });
	const s = scheduleDraft(p);
	assert.equal(s.name, "svc-1 tests");
	assert.equal(s.prompt, "run the tests in svc-1");
	assert.deepEqual(s.repos, ["https://github.com/example/svc-1"]);
	assert.equal(s.agent, "claude");
	assert.deepEqual(s.when, { kind: "cron", expr: "30 8 * * 1-5" });
	// Nothing was said of access: the form keeps its defaults.
	assert.equal(s.credentials, undefined);
	assert.equal(s.network, undefined);
});

test("a schedule of a listed workflow opens New schedule on it", () => {
	const p = proposalOf({ kind: "create_schedule", workflow: "inbox-triage", when: { kind: "at", cron: null, at: "2030-01-02T07:15" } }, known);
	assert.deepEqual(formOf(p), { name: "schedule-new", def: "inbox-triage" });
	assert.deepEqual(scheduleDraft(p).when, { kind: "at", local: "2030-01-02T07:15" });
});

test("what the sentence did not say stays empty: no name, no time, no agent, no access", () => {
	const p = proposalOf({ kind: "create_workflow", prompt: "check the logs", when: { kind: "unspecified", cron: null, at: null } }, known);
	const d = workflowDraft(p);
	assert.equal(d.name, "");
	assert.equal(d.prompt, "check the logs");
	assert.deepEqual(d.repos, []);
	assert.deepEqual(d.credentials, []);
	assert.equal(p.fill.when, undefined);
	assert.equal(p.fill.agent, undefined);
	const s = scheduleDraft(p);
	assert.equal(s.when, undefined);
	assert.equal(s.agent, undefined);
});

test("a time that is not a time is dropped and said, never guessed", () => {
	const a = proposalOf({ kind: "create_schedule", prompt: "x", when: { kind: "cron", cron: "every morning", at: null } }, known);
	assert.equal(a.fill.when, undefined);
	assert.deepEqual(a.dropped, ["time every morning"]);
	const b = proposalOf({ kind: "create_schedule", prompt: "x", when: { kind: "at", cron: null, at: "tomorrow" } }, known);
	assert.equal(b.fill.when, undefined);
	assert.deepEqual(b.dropped, ["time tomorrow"]);
});

test("a workflow keeps the agent, model, machine and delegation the sentence named", () => {
	const p = proposalOf({ kind: "create_workflow", name: "Docs", prompt: "fix the docs", agent: "pi", model: "local/qwen3", machine: "pico", delegate: true, repos: ["example/app"] }, known);
	const d = workflowDraft(p);
	assert.deepEqual(d.harness, { kind: "preset", id: "pi" });
	assert.equal(d.model, "local/qwen3");
	assert.equal(d.machine, "m1");
	assert.equal(d.delegate, true);
	assert.deepEqual(d.repos, ["https://github.com/example/app"]);
});

test("a time reads in words on the banner", () => {
	assert.equal(whenText({ kind: "cron", expr: "0 9 * * *" }), "Every day at 9:00");
	assert.equal(whenText({ kind: "at", local: "2030-01-02T07:15" }), "Once, 2030-01-02 at 07:15");
});

test("a proposal reaches the form it is for, once", () => {
	const asked = { text: "x", by: "m", dropped: [] };
	handOff({ form: "schedule", draft: { repos: [] }, asked });
	assert.equal(takeHandOff("workflow"), null);
	assert.deepEqual(takeHandOff("schedule")?.asked, asked);
	assert.equal(takeHandOff("schedule"), null);
});
