import { test } from "node:test";
import assert from "node:assert/strict";
import { flat, type Layer } from "./grad-paint.ts";
import { PLACES, SHORTLIST, capTarget, dress, placeFrom, sectionOf, statusOf, stepIn } from "./grad-place.ts";
import { TREATMENTS } from "./grad-specs.ts";

test("every page belongs to the section its sidebar entry is in", () => {
	for (const v of ["chat", "calls", "call"]) assert.equal(sectionOf(v), "chat", v);
	for (const v of ["list", "agent", "changes", "browser", "new", "approvals", "approval"]) assert.equal(sectionOf(v), "agents", v);
	for (const v of ["workflows", "workflow-run", "schedules", "schedule-edit"]) assert.equal(sectionOf(v), "runs", v);
	for (const v of ["artifacts", "artifact", "transcripts", "transcript"]) assert.equal(sectionOf(v), "library", v);
	for (const v of ["hosts", "network", "github", "github-pr", "device"]) assert.equal(sectionOf(v), "fleet", v);
	for (const v of ["config", "profile"]) assert.equal(sectionOf(v), "settings", v);
	assert.equal(sectionOf(""), "agents", "the home page is the agent list");
});

test("a status mark's classes name its status, stalled and starting with their buckets", () => {
	assert.equal(statusOf("ag-state needs"), "needs");
	assert.equal(statusOf("ag-state stalled"), "needs");
	assert.equal(statusOf("term-screen tone-needs"), "needs");
	assert.equal(statusOf("ag-state working"), "working");
	assert.equal(statusOf("term-screen tone-starting"), "working");
	assert.equal(statusOf("ag-state failed"), "failed");
	assert.equal(statusOf("ag-state idle"), "idle");
	assert.equal(statusOf("ag-state stopped"), "idle");
	assert.equal(statusOf("term-screen tone-done"), "idle");
	// A word inside another class is not a status.
	assert.equal(statusOf("needs-wrap"), "idle");
});

test("the placement comes from the address, then the saved one, else the whole page wash", () => {
	const max = PLACES.length - 1;
	assert.equal(PLACES[9].name, "Whole page");
	assert.equal(placeFrom("?place=3&grad=1", "5", max), 3);
	assert.equal(placeFrom("?grad=1", "5", max), 5);
	assert.equal(placeFrom("?place=0", null, max), 0);
	assert.equal(placeFrom(`?place=${max + 1}`, null, max), 9);
	assert.equal(placeFrom("?place=x", "zz", max), 9);
});

test("the arrows step through the shortlist only, round the ends, from any treatment", () => {
	const list = [1, 3, 39];
	assert.equal(stepIn(list, 1, 1), 3);
	assert.equal(stepIn(list, 39, 1), 1);
	assert.equal(stepIn(list, 1, -1), 39);
	// A treatment opened by its number outside the list steps to its neighbours in the list.
	assert.equal(stepIn(list, 20, 1), 39);
	assert.equal(stepIn(list, 20, -1), 3);
	assert.equal(stepIn(list, 50, 1), 1);
	assert.equal(stepIn(list, 0, -1), 39);
});

test("the shortlist is twelve treatments that exist, the asked-for five among them", () => {
	assert.equal(SHORTLIST.length, 12);
	assert.equal(new Set(SHORTLIST).size, 12);
	for (const n of SHORTLIST) assert.ok(n >= 1 && n <= TREATMENTS.length, `${n}`);
	for (const n of [1, 39, 3, 61, 98]) assert.ok(SHORTLIST.includes(n), `${n}`);
	assert.ok(new Set(SHORTLIST.map((n) => TREATMENTS[n - 1].family)).size >= 9, "across the families");
});

test("dressing a texture keeps its screens and puts the placement's shape and inks on it", () => {
	const base: Layer[] = [
		{ ink: "#ff6b3d", shape: flat(0.2), screen: { kind: "dots", cell: 6, angle: 45 }, dx: 0 },
		{ ink: "#ffb511", shape: flat(0.2), screen: { kind: "grain", amt: 1 }, dx: 60, dy: -120, tooth: 0.06 },
		{ ink: "#ff48b0", shape: flat(0.2), screen: { kind: "stipple", px: 1 } },
	];
	const out = dress(base, flat(1), ["#00838a", "#5ec8e5"]);
	assert.deepEqual(out.map((l) => l.screen.kind), ["dots", "grain", "stipple"]);
	assert.deepEqual(out.map((l) => l.ink), ["#00838a", "#5ec8e5", "#00838a"]);
	assert.equal(out[0].shape(5, 5, 10, 10), 1, "the first ink fills the placement's shape");
	assert.ok(out[1].shape(5, 5, 10, 10) <= 1);
	// Off register by a few px, not by a whole shape's offset.
	assert.ok(Math.abs(out[1].dx ?? 0) <= 8 && Math.abs(out[1].dy ?? 0) <= 8);
	assert.equal(out[1].tooth, 0.06);
	// Without inks of its own the placement prints the texture's.
	assert.deepEqual(dress(base, flat(1)).map((l) => l.ink), base.map((l) => l.ink));
});

test("text keeps 4.5:1 at least, body text more, and never more than it had", () => {
	assert.equal(capTarget(15), 7);
	assert.equal(capTarget(5), 4.5);
	assert.equal(capTarget(4), 4);
	for (const b of [3, 4.5, 4.6, 6, 9, 12, 20]) {
		assert.ok(capTarget(b) <= b, `${b}`);
		assert.ok(capTarget(b) >= Math.min(b, 4.5), `${b}`);
	}
});
