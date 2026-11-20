import { test } from "node:test";
import assert from "node:assert/strict";
import { connected, endedCode, exitTitle, GRACE_MS, initial, lastOutput, lost, MAX_TERM_TRIES, tryLimit, within, QUIET_MS, retryDelay, settle, showsReconnecting, termEnded, termGaveUp, termLink, termNotice } from "./link-state.ts";

test("a machine that drops keeps its agents on screen, reconnecting, until the grace runs out", () => {
	const up = connected();
	const down = lost(up, 1000);
	assert.equal(down.link, "online");
	assert.equal(down.reconnecting, true);
	assert.deepEqual(settle(down, 1000 + GRACE_MS - 1), down);
	const off = settle(down, 1000 + GRACE_MS);
	assert.equal(off.link, "offline");
	assert.equal(off.offlineSince, 1000, "offline since it dropped, not since the grace ran out");
});

test("failed retries do not restart the grace: a machine that stays down goes offline on time", () => {
	let s = lost(connected(), 0);
	s = lost(settle(s, 3000), 3000);
	s = lost(settle(s, 6000), 6000);
	assert.equal(settle(s, GRACE_MS).link, "offline");
});

test("a machine that came back starts a fresh grace on its next drop", () => {
	const back = connected();
	const s = lost(back, 20_000);
	assert.equal(settle(s, 20_000 + GRACE_MS - 1).link, "online");
	assert.equal(settle(s, 20_000 + GRACE_MS).offlineSince, 20_000);
});

test("a machine never reached shows connecting, then offline with no last-seen time", () => {
	const s = lost(initial(500), 900);
	assert.equal(settle(s, 500 + GRACE_MS - 1).link, "connecting");
	const off = settle(s, 500 + GRACE_MS);
	assert.equal(off.link, "offline");
	assert.equal(off.offlineSince, null);
});

test("an offline machine keeps the time it was last reached while retries fail", () => {
	const off = settle(lost(connected(), 1000), 1000 + GRACE_MS);
	const again = settle(lost(off, 50_000), 90_000);
	assert.equal(again.link, "offline");
	assert.equal(again.offlineSince, 1000);
});

test("the first retry is immediate, then they back off from a quarter second to ten, each spread by up to a fifth so tabs do not retry in step", () => {
	const low = () => 0;
	const high = () => 0.999999;
	assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 7, 9].map((n) => retryDelay(n, low)), [0, 250, 500, 1000, 2000, 4000, 8000, 10_000, 10_000]);
	assert.equal(retryDelay(0, high), 0, "a dropped stream is tried again at once: a restarted dined's socket waits for it");
	for (const n of [1, 3, 9]) {
		assert.ok(retryDelay(n, high) > retryDelay(n, low));
		assert.ok(retryDelay(n, high) <= retryDelay(n, low) * 1.2);
	}
});

test("a drop shorter than QUIET_MS shows nothing: a dined restart passes unseen", () => {
	const base = { open: false, opened: true, machine: lost(connected(), 1000), downSince: 1000, now: 1000 };
	assert.equal(termNotice(base), "none");
	assert.equal(termNotice({ ...base, now: 1000 + QUIET_MS - 1 }), "none");
	assert.equal(termNotice({ ...base, now: 1000 + QUIET_MS }), "reconnecting");
	assert.equal(showsReconnecting(base.machine, 1000 + QUIET_MS - 1), false, "the machine's dot stays quiet too");
	assert.equal(showsReconnecting(base.machine, 1000 + QUIET_MS), true);
	assert.equal(showsReconnecting(connected(), 1000 + QUIET_MS), false);
	assert.ok(QUIET_MS < GRACE_MS);
});

test("a terminal whose stream drops says only 'reconnecting', once the drop outlasts QUIET_MS, until the grace runs out or its machine is offline", () => {
	const up = connected();
	const base = { open: false, opened: true, machine: up, downSince: 1000, now: 1000 };
	assert.equal(termNotice({ ...base, open: true }), "none");
	assert.equal(termNotice({ ...base, now: 1000 + QUIET_MS }), "reconnecting");
	assert.equal(termNotice({ ...base, now: 1000 + GRACE_MS - 1 }), "reconnecting");
	assert.equal(termNotice({ ...base, now: 1000 + GRACE_MS }), "disconnected");
	assert.equal(termNotice({ ...base, machine: settle(lost(up, 0), GRACE_MS) }), "disconnected", "its machine is offline: say so at once");
});

test("a terminal not open yet says connecting, then disconnected if it never opens", () => {
	const base = { open: false, opened: false, machine: initial(0), downSince: null, now: 0 };
	assert.equal(termNotice(base), "connecting");
	assert.equal(termNotice({ ...base, downSince: 0, now: GRACE_MS }), "disconnected");
});

test("a terminal stream that opens and ends at once never resets its retries, so it gives up instead of reconnecting forever", () => {
	let t = termLink();
	for (let i = 0; i < MAX_TERM_TRIES - 1; i++) {
		t = termEnded(t, 1000 + i);
		assert.equal(termGaveUp(t), false, `try ${i}`);
	}
	assert.equal(t.downSince, 1000, "the outage began with the first drop, not the last");
	t = termEnded(t, 2000);
	assert.equal(termGaveUp(t), true);
	assert.equal(termNotice({ open: false, opened: true, machine: connected(), downSince: 1000, now: 1001, gaveUp: true }), "failed");
});

test("an agent dined reports exited has ended, with no session needed to say so", () => {
	assert.equal(endedCode(null, { state: "exited", code: -1 }), -1, "a lost session (code -1) is an exit, never a connection to retry");
	assert.equal(endedCode(null, { state: "working" }), null);
	assert.equal(endedCode(3, { state: "working" }), 3, "the session's own exit frame comes first");
	assert.equal(endedCode(null, { state: "exited", code: 0 }), 0);
});

test("an exited agent's terminal is titled with its code, and its last output is what it last showed", () => {
	assert.equal(exitTitle({ code: -1, stopped: false, shell: false }), "Agent exited (code -1)");
	assert.equal(exitTitle({ code: 2, stopped: false, shell: false }), "Agent exited (code 2)");
	assert.equal(exitTitle({ code: 0, stopped: false, shell: false }), "The agent finished");
	assert.equal(exitTitle({ code: 1, stopped: true, shell: false }), "The agent was stopped");
	assert.equal(exitTitle({ code: 1, stopped: false, shell: true }), "The shell exited with code 1");
	assert.equal(lastOutput("", "  Error: out of credits  "), "Error: out of credits", "nothing on screen: the last line dined saw");
	assert.equal(lastOutput("line one\nline two\n\n", "older"), null, "the screen shows it already");
	assert.equal(lastOutput("", null), null);
});

test("a try that has not opened within its time fails, so the next one starts, and what it opens later is closed", async () => {
	let closed = 0;
	let open!: (v: { close(): void }) => void;
	const slow = new Promise<{ close(): void }>((r) => (open = r));
	await assert.rejects(within(slow, 10), /did not open within 10 ms/);
	open({ close: () => closed++ });
	await new Promise((r) => setTimeout(r, 0));
	assert.equal(closed, 1, "the late stream is not left open");
	const fast = await within(Promise.resolve({ close: () => closed++ }), 10);
	assert.ok(fast);
	assert.equal(closed, 1);
});

test("each try gets longer to open, so a slow but healthy link still opens", () => {
	assert.deepEqual([0, 1, 2, 3, 4, 9].map(tryLimit), [2000, 4000, 8000, 16_000, 16_000, 16_000]);
});
