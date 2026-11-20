import { test } from "node:test";
import assert from "node:assert/strict";
import { badge, fresh, headline, merge, rows } from "./inbox.ts";
import type { InboxItem, Notice } from "./types";

const n = (id: string, at_ms: number, o: Partial<Notice> = {}): Notice => ({ id, kind: "needs_input", at_ms, machine: "lab", title: "fix-login", text: "", link: `/a/m1/${id}`, ...o });
const item = (id: string, at: number, read = false): InboxItem => ({ notice: n(id, at), read });

test("bells of every machine merge newest first and keep which machine each came from", () => {
	const all = merge([
		{ machine: "m1", items: [item("a", 10), item("c", 30)] },
		{ machine: "m2", items: [item("b", 20, true)] },
	]);
	assert.deepEqual(
		all.map((e) => [e.machine, e.notice.id]),
		[
			["m1", "c"],
			["m2", "b"],
			["m1", "a"],
		],
	);
});

test("each agent message is a row of its own; platform events of one kind fold into one quiet row", () => {
	const at = (id: string, at: number, kind: Notice["kind"], read = false): InboxItem => ({ notice: n(id, at, { kind }), read });
	const all = merge([
		{
			machine: "m1",
			items: [at("m1", 50, "message"), at("f1", 40, "finished"), at("f2", 30, "finished"), at("x", 20, "agent_failed", true), at("m2", 10, "message", true), at("f3", 5, "finished", true)],
		},
	]);
	const r = rows(all);
	assert.deepEqual(
		r.map((row) => row.entries.map((e) => e.notice.id)),
		[["m1"], ["f1", "f2", "f3"], ["x"], ["m2"]],
	);
	// The badge counts rows with something unread: three finished agents are one.
	assert.equal(badge(r), 2);
});

test("the same notice from one machine shows once, but two machines may each have their own", () => {
	const all = merge([
		{ machine: "m1", items: [item("a", 10), item("a", 10)] },
		{ machine: "m2", items: [item("a", 10)] },
	]);
	assert.equal(all.length, 2);
});

test("headlines read as the machines word them", () => {
	assert.equal(headline("message", "Nightly digest"), "Nightly digest");
	assert.equal(headline("needs_input", "api"), "api needs your input");
	assert.equal(headline("sandbox_failed", "api"), "The sandbox of api failed");
	assert.equal(headline("device_added", "iPhone app"), "iPhone app was added to your fleet");
	assert.equal(headline("run_failed", "Nightly"), "Nightly failed");
	assert.equal(headline("machine_offline", "lab"), "lab is offline");
	assert.equal(headline("machine_back", "lab"), "lab is back online");
	assert.equal(headline("memory_pressure", "lab"), "lab is low on memory");
	assert.equal(headline("github_needs_you", "acme/widget#12 Cache thumbnails"), "acme/widget#12 Cache thumbnails needs you");
});

test("the desktop app pops up new unread agent messages only, and nothing on its first read", () => {
	const at = (id: string, kind: Notice["kind"], read = false): InboxItem => ({ notice: n(id, 10, { kind }), read });
	const before = merge([{ machine: "m1", items: [at("m1", "message")] }]);
	const after = merge([{ machine: "m1", items: [at("m1", "message"), at("m2", "message"), at("m3", "message", true), at("f1", "finished")] }]);
	assert.deepEqual(
		fresh(before, after).map((e) => e.notice.id),
		["m2"],
	);
	assert.deepEqual(fresh(null, after), []);
});
