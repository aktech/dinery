import { test } from "node:test";
import assert from "node:assert/strict";
import { savedView } from "./view.ts";

test("a reload comes back to the screen it left", () => {
	for (const v of [
		{ name: "agent", machine: "m1", agent: "a1:0" },
		{ name: "settings", machine: "m1", agent: "a1:0" },
		{ name: "browser", machine: "m1", agent: "a1:0" },
		{ name: "changes", machine: "m1", agent: "a1:0" },
		{ name: "new" },
		{ name: "config", section: "agent-defaults" },
		{ name: "config", section: "sandboxes", machine: "m1" },
		{ name: "list" },
		{ name: "schedules" },
		{ name: "schedule-new" },
		{ name: "schedule", id: "s1" },
		{ name: "schedule-edit", id: "s1" },
		{ name: "workflows" },
		{ name: "workflow-new" },
		{ name: "workflow", id: "w1" },
		{ name: "workflow-edit", id: "w1" },
		{ name: "workflow-run", id: "w1", run: "r1" },
		{ name: "network" },
		{ name: "hosts" },
		{ name: "changes", machine: "m1", agent: "a1:0", project: "web", file: "src/a.ts" },
		{ name: "config", section: "agent-defaults", file: "CLAUDE.md" },
	])
		assert.deepEqual(savedView({ view: v }, "reload"), v);
});

test("history the app did not write opens the list", () => {
	for (const state of [null, undefined, "x", {}, { view: null }, { view: { name: "config", section: "nope" } }, { view: { name: "agent" } }, { view: { name: "agent", machine: 1, agent: "a" } }, { view: { name: "nope" } }])
		assert.deepEqual(savedView(state, "reload"), { name: "list" });
});

test("a saved new-schedule screen from when schedules named an agent comes back without it", () => {
	assert.deepEqual(savedView({ view: { name: "schedule-new", agent: "w1:0" } }, "reload"), { name: "schedule-new" });
	assert.deepEqual(savedView({ view: { name: "schedules", agent: "w1:0" } }, "reload"), { name: "schedules" });
});

test("only the view's own fields come back", () => {
	assert.deepEqual(savedView({ view: { name: "config", section: "agent-defaults", extra: "x" } }, "reload"), { name: "config", section: "agent-defaults" });
	assert.deepEqual(savedView({ view: { name: "changes", machine: "m", agent: "a", extra: 1 } }, "back_forward"), { name: "changes", machine: "m", agent: "a" });
});

test("opening the app's address afresh starts at the list", () => {
	const state = { view: { name: "profile" } };
	assert.deepEqual(savedView(state, "navigate"), { name: "list" });
	assert.deepEqual(savedView(state, undefined), { name: "list" });
});

test("a reload of Profile comes back to Profile, and of an earlier Settings section to where it moved", () => {
	assert.deepEqual(savedView({ view: { name: "profile" } }, "reload"), { name: "profile" });
	assert.deepEqual(savedView({ view: { name: "config", section: "device" } }, "reload"), { name: "profile" });
	assert.deepEqual(savedView({ view: { name: "config", section: "files" } }, "reload"), { name: "config", section: "agent-defaults" });
});

test("a Settings screen saved without a section comes back as its first section", () => {
	assert.deepEqual(savedView({ view: { name: "config" } }, "reload"), { name: "config", section: "agent-defaults" });
});
