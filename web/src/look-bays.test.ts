import { test } from "node:test";
import assert from "node:assert/strict";
import { bays, tally } from "./look-bays.ts";

const m = (id: string, name: string) => ({ id, name });

test("each machine is one bay holding its agents in list order, machines with none kept empty", () => {
	const got = bays(
		[
			{ key: "a", machine: m("w", "workstation"), b: "working" },
			{ key: "b", machine: m("r", "rack"), b: "needs" },
			{ key: "c", machine: m("w", "workstation"), b: "idle" },
		],
		[m("w", "workstation"), m("r", "rack"), m("s", "studio")],
	);
	assert.deepEqual(
		got.map((g) => [g.name, g.cells.map((c) => c.key)]),
		[
			["workstation", ["a", "c"]],
			["rack", ["b"]],
			["studio", []],
		],
	);
});

test("an agent on a machine the fleet does not list still gets a bay", () => {
	const got = bays([{ key: "a", machine: m("x", "laptop"), b: "idle" }], []);
	assert.deepEqual(got.map((g) => g.name), ["laptop"]);
});

test("the tally counts each state, in the list's order of states", () => {
	const t = tally([{ b: "idle" }, { b: "working" }, { b: "working" }, { b: "needs" }]);
	assert.deepEqual(t, [
		["needs", 1],
		["working", 2],
		["idle", 1],
		["stopped", 0],
	]);
});
