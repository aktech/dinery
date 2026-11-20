import { test } from "node:test";
import assert from "node:assert/strict";
import { actionsFor, costText, durationText, hasLive, limitsProblem, mergedCalls, outcomeLine, stateTone } from "./calls-view.ts";
import type { Call, CallLimits } from "./types";

const call = (id: string, created_ms: number, more: Partial<Call> = {}): Call => ({
	id,
	ask: { to: "+442079460123", business: "Example Bistro", on_behalf_of: "Bob", goal: "Book a table for 2." },
	state: "ended",
	created_ms,
	workspace: "ws000001",
	agent: null,
	agent_title: "Dinner plans",
	owner: null,
	...more,
});

test("calls waiting for an answer come first, then live ones, then the rest newest first, each with its machine", () => {
	const all = mergedCalls([
		["m1", [call("a", 1), call("b", 2, { state: "in_progress" })]],
		["m2", [call("c", 3), call("d", 0, { state: "awaiting_approval" })]],
	]);
	assert.deepEqual(
		all.map((k) => [k.machine, k.call.id]),
		[
			["m2", "d"],
			["m1", "b"],
			["m2", "c"],
			["m1", "a"],
		],
	);
});

test("only a waiting call can be approved or declined, and only a live one hung up", () => {
	assert.deepEqual(actionsFor(call("a", 1, { state: "awaiting_approval" }), true), ["approve", "decline"]);
	for (const s of ["dialing", "ringing", "in_progress"] as const) assert.deepEqual(actionsFor(call("a", 1, { state: s }), true), ["hang_up"], s);
	for (const s of ["ended", "failed", "declined", "expired"] as const) assert.deepEqual(actionsFor(call("a", 1, { state: s }), true), [], s);
	// A viewer sees the call but answers nothing.
	assert.deepEqual(actionsFor(call("a", 1, { state: "awaiting_approval" }), false), []);
});

test("the list is read often while any call waits or is live", () => {
	assert.equal(hasLive([{ machine: "m", call: call("a", 1) }]), false);
	assert.equal(hasLive([{ machine: "m", call: call("a", 1, { state: "ringing" }) }]), true);
	assert.equal(hasLive([{ machine: "m", call: call("a", 1, { state: "awaiting_approval" }) }]), true);
});

test("tones, cost, duration and the outcome line read plainly", () => {
	assert.equal(stateTone("awaiting_approval"), "needs");
	assert.equal(stateTone("in_progress"), "run");
	assert.equal(stateTone("failed"), "bad");
	assert.equal(stateTone("ended"), "ok");
	assert.equal(costText(424), "$0.42");
	assert.equal(costText(undefined), null);
	assert.equal(durationText(1000, 151_000), "2 min 30 s");
	assert.equal(durationText(1000, 31_000), "30 s");
	assert.equal(outcomeLine(call("a", 1, { outcome: { achieved: true, summary: "Booked.", payment_requested: false } })), "Booked.");
	assert.equal(outcomeLine(call("a", 1, { state: "failed", ended_reason: "customer-busy" })), "customer-busy");
	assert.equal(outcomeLine(call("a", 1, { state: "declined" })), "Declined");
});

test("limits outside what dined accepts are named before saving", () => {
	const ok: CallLimits = { max_minutes: 5, per_day: 5, daily_spend_usd: 5, record: true };
	assert.equal(limitsProblem(ok), null);
	assert.match(limitsProblem({ ...ok, max_minutes: 16 }) ?? "", /1 to 15 minutes/);
	assert.match(limitsProblem({ ...ok, per_day: 0 }) ?? "", /calls per day/i);
	assert.match(limitsProblem({ ...ok, daily_spend_usd: 101 }) ?? "", /\$1 to \$100/);
	assert.match(limitsProblem({ ...ok, max_minutes: 2.5 }) ?? "", /whole/);
});
