import { test } from "node:test";
import assert from "node:assert/strict";
import { bays, fitCells, tally } from "./look-bays.ts";
import type { Bucket } from "./route.ts";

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

test("a machine's cells stay on one line: as many as fit, the needs-you ones first, the rest counted", () => {
	const cells = Array.from({ length: 30 }, (_, i) => ({ key: `a${i}`, b: (i === 29 ? "needs" : i % 2 ? "working" : "idle") as Bucket }));
	// The widths the row has beside a machine's name and count: a wide desk, a 1024 window, a phone.
	for (const width of [117, 96, 150, 60]) {
		const f = fitCells(cells, width);
		assert.ok(f.shown.length * 12 - 4 + (f.more ? 32 : 0) <= width, `${width}px: ${f.shown.length} cells and +${f.more} fit`);
		assert.equal(f.shown.length + f.more, 30);
		assert.equal(f.shown[0].b, "needs");
	}
	const few = fitCells(cells.slice(0, 8), 117);
	assert.deepEqual([few.shown.length, few.more], [8, 0]);
});
