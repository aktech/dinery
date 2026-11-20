import { test } from "node:test";
import assert from "node:assert/strict";
import { workflowFill } from "./workflow-fill.ts";
import type { AgentDef } from "./types";

const def: AgentDef = {
	id: "mail-check",
	name: "Mail check",
	icon: "mail",
	description: "",
	harness: { kind: "preset", id: "pi" },
	model: "lab/gpu",
	instructions: "Be brief.",
	prompt: "Summarise my inbox",
	repos: ["https://github.com/example/widget"],
	credentials: ["google-alice"],
	network: { allowlist: true, allow: ["gmail.googleapis.com"], deny: [] },
	machine: "m-1",
	size: { cpus: null, memory_mib: 4096 },
	delegate: true,
	untrusted_input: true,
	bare: {},
	browser_profiles: ["work"],
	builtin: false,
	created_ms: 0,
	updated_ms: 0,
	deleted: false,
};

test("every value of a workflow fills New agent, editable", () => {
	const f = workflowFill(def);
	assert.equal(f.prompt, "Summarise my inbox");
	assert.equal(f.profile, "bare");
	assert.deepEqual(f.workflow, { id: "mail-check", name: "Mail check", model: "lab/gpu", instructions: "Be brief.", memory_mib: 4096 });
	const p = f.proposed!;
	assert.equal(p.agent, "pi");
	assert.deepEqual(p.repos, ["https://github.com/example/widget"]);
	assert.equal(p.machine, "m-1");
	assert.deepEqual(p.credentials, ["google-alice"]);
	assert.deepEqual(p.network, def.network);
	assert.equal(p.delegate, 1);
	assert.deepEqual(p.browser_profiles, ["work"]);
	// A command line goes to the command field; Claude Code by its id.
	assert.equal(workflowFill({ ...def, harness: { kind: "command", line: "make check" } }).command, "make check");
	assert.equal(workflowFill({ ...def, harness: { kind: "claude" }, bare: null }).proposed!.agent, "claude");
	assert.equal(workflowFill({ ...def, bare: null }).profile, undefined);
});
