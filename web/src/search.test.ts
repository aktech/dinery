import { test } from "node:test";
import assert from "node:assert/strict";
import { allHits, firstChoice, search, SOURCES, type Hit, type Sources } from "./search.ts";
import { SIDE_GROUPS } from "./side-sections.ts";
import type { Row } from "./model.ts";
import type { MachineState } from "./dine";
import type { AgentDef, GhItem } from "./types";
import type { Schedule } from "./schedules-view.ts";

const machine = (id: string, name: string) => ({ machine: { id, name, relay: "r" }, link: "online", workspaces: [] }) as unknown as MachineState;
const row = (m: string, mname: string, id: string, prompt: string, repo: string): Row => ({
	machine: { id: m, name: mname, relay: "r" },
	agent: { id, harness: { kind: "claude" }, prompt, status: { state: "idle" } },
	workspace: { id: id.split(".")[0], name: "w", state: "running", detail: null, projects: [repo], agents: [], ports: [], browser_port: null, policy: { network: { allowlist: false, allow: [], deny: [] }, credentials: [], mounts: [], cpus: 1, memory_mib: 512 } },
});
const def = (id: string, name: string) => ({ id, name, description: "Sorts the inbox", prompt: "triage" }) as unknown as AgentDef;
const sched = (id: string, name: string) => ({ id, name, paused: true }) as unknown as Schedule;
const pr = (repo: string, number: number, title: string) => ({ repo, number, title, author: "alice" }) as unknown as GhItem;

const data: Sources = {
	rows: [row("m1", "atlas", "ws1.a", "Fix the sidebar search", "dine"), row("m2", "pico", "ws2.a", "Add pi models", "pi-mono")],
	machines: [machine("m1", "atlas"), machine("m2", "pico")],
	workflows: [def("inbox-triage", "Inbox triage")],
	schedules: [sched("s1", "Nightly deps")],
	github: [pr("example/app", 42, "Speed up the build")],
	artifacts: [{ machine: "m1", artifact: { id: "0123456789abcdef", title: "Q3 sales report", format: "markdown", size: 10, created_ms: 1, workspace: "ws1", agent: "ws1", agent_title: "Weekly numbers", owner: null } }],
};
const stop = (label: string): Hit => ({ key: `stop:${label}`, group: "Actions", label, sub: "", danger: true });
const hits = () => [...allHits(data), stop("Stop Fix the sidebar search"), stop("Stop Add pi models")];
const top = (q: string) => {
	const shown = search(hits(), q);
	return shown[firstChoice(shown)];
};

test("every sidebar section is a search source", () => {
	for (const s of SIDE_GROUPS.flatMap((g) => g.sections)) assert.ok(s.id in SOURCES, `${s.id} has no search source`);
});

test("typing an agent's words opens that agent, not its stop", () => {
	assert.equal(top("sidebar")?.key, "agent:m1/ws1.a");
	const shown = search(hits(), "sidebar");
	assert.equal(shown.at(-1)?.danger, true, "the stop is listed last");
});

test("stops and deletes come after every result that goes somewhere", () => {
	const shown = search(hits(), "pi");
	const firstDanger = shown.findIndex((h) => h.danger);
	assert.ok(firstDanger > 0);
	assert.ok(shown.slice(firstDanger).every((h) => h.danger));
});

test("with only stops matching, nothing is chosen until the person moves to one", () => {
	assert.equal(firstChoice(search(hits(), "stop")), -1);
});

test("nothing typed lists no stops", () => {
	assert.ok(search(hits(), "").every((h) => !h.danger));
});

test("workflows, hosts, schedules, repositories, GitHub and settings are found", () => {
	assert.deepEqual(top("inbox")?.to, { view: { name: "workflow", id: "inbox-triage" } });
	assert.deepEqual(top("atlas")?.to, { nav: { kind: "host", id: "m1" } });
	assert.deepEqual(top("pico")?.to, { nav: { kind: "host", id: "m2" } });
	assert.deepEqual(top("nightly")?.to, { view: { name: "schedule", id: "s1" } });
	assert.deepEqual(top("pi-mono")?.to, { nav: { kind: "repo", name: "pi-mono" } });
	assert.deepEqual(top("speed build")?.to, { view: { name: "github-pr", repo: "example/app", number: 42 } });
	assert.deepEqual(top("credentials")?.to, { view: { name: "config", section: "credentials" } });
	assert.deepEqual(top("q3 sales")?.to, { view: { name: "artifact", id: "0123456789abcdef" } });
	// Found by the agent that published it, too.
	assert.deepEqual(top("weekly numbers")?.to, { view: { name: "artifact", id: "0123456789abcdef" } });
	assert.deepEqual(top("artifacts")?.to, { view: { name: "artifacts" } });
});

test("an agent is found by its id and its repository", () => {
	assert.equal(search(hits(), "ws2.a")[0]?.label, "Add pi models");
	assert.ok(search(hits(), "dine").some((h) => h.label === "Fix the sidebar search"));
});

test("a whole-name match beats a match inside other words", () => {
	// "pico" names the host Pico and appears in no agent's name: the host wins.
	assert.equal(search(hits(), "pico")[0]?.group, "Hosts");
});

test("typing bare offers New agent on Bare", () => {
	assert.deepEqual(top("bare")?.to, { view: { name: "new", profile: "bare" } });
});

test("a bare agent's result is marked bare, and a full one is not", () => {
	const bare = { ...data, rows: [{ ...data.rows[0], workspace: { ...data.rows[0].workspace, bare: {} } }, data.rows[1]] };
	const marked = allHits(bare).filter((h) => h.bare).map((h) => h.key);
	assert.deepEqual(marked, ["agent:m1/ws1.a"]);
});
