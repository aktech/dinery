import { test } from "node:test";
import assert from "node:assert/strict";
import { Dictation, type DictationState } from "./voice-dictation.ts";
import type { EngineEvent, VoiceEngine } from "./voice-engine.ts";

/** An engine the test speaks through, recording what dictation asked of it. */
function fake(opts: { fail?: string; finish?: (say: (e: EngineEvent) => void) => Promise<void> } = {}) {
	let on: (e: EngineEvent) => void = () => {};
	const log: string[] = [];
	const engine: VoiceEngine = {
		...(opts.finish && {
			finish: () => {
				log.push("finish");
				return opts.finish!(on);
			},
		}),
		name: "Local speech",
		async start(f) {
			log.push("start");
			if (opts.fail) throw new Error(opts.fail);
			on = f;
		},
		speak() {
			log.push("speak");
			return 0;
		},
		hush() {},
		speaking: () => false,
		close() {
			log.push("close");
		},
	};
	return { engine, log, say: (e: EngineEvent) => on(e) };
}

function rig(opts: Parameters<typeof fake>[0] = {}) {
	const f = fake(opts);
	const states: DictationState[] = [];
	let now = 1000;
	const d = new Dictation({ engine: () => f.engine, onState: (s) => states.push(s), now: () => now });
	return { ...f, d, states, last: () => states.at(-1)!, tick: (ms: number) => void (now += ms) };
}

test("finishing gives everything said, the stretches joined by spaces, and lets the microphone go", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "ready" });
	r.say({ kind: "turn", text: "fix the login test" });
	r.say({ kind: "turn", text: "  then push it " });
	assert.equal(await r.d.finish(), "fix the login test then push it");
	assert.deepEqual(r.log, ["start", "close"]);
	assert.equal(r.last().phase, "off");
});

test("words still being heard when the person finishes are kept", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "turn", text: "fix the bug" });
	r.say({ kind: "partial", text: "and add a" });
	assert.equal(await r.d.finish(), "fix the bug and add a");
});

test("nothing is typed while recording: what is heard so far is in the state, for the record view", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "turn", text: "fix" });
	r.say({ kind: "partial", text: "the" });
	assert.deepEqual({ text: r.last().text, draft: r.last().draft }, { text: "fix", draft: "the" });
});

test("cancelling throws away what was said and lets the microphone go", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "turn", text: "never mind" });
	r.d.cancel();
	assert.deepEqual(r.log, ["start", "close"]);
	assert.deepEqual(r.last(), { phase: "off", text: "", draft: "", tail: "", error: null, since: null });
	r.say({ kind: "turn", text: "late" });
	assert.equal(await r.d.finish(), "", "nothing heard after it stopped counts");
});

test("it is recording from the moment it starts, with when it started for the timer", async () => {
	const r = rig();
	const p = r.d.start();
	assert.deepEqual([r.last().phase, r.last().since], ["starting", 1000]);
	await p;
	r.tick(500);
	r.say({ kind: "ready" });
	assert.deepEqual([r.last().phase, r.last().since], ["recording", 1000]);
});

test("dictation only listens: it never speaks", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "turn", text: "hello" });
	await r.d.finish();
	assert.ok(!r.log.includes("speak"));
});

test("an engine that cannot start says why, and lets the microphone go", async () => {
	const r = rig({ fail: "No microphone" });
	await r.d.start();
	assert.deepEqual(r.last(), { phase: "error", text: "", draft: "", tail: "", error: "No microphone", since: null });
	assert.deepEqual(r.log, ["start", "close"]);
});

test("an error while recording stops it and says why", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "error", message: "The speech server went away" });
	assert.equal(r.last().phase, "error");
	assert.equal(r.last().error, "The speech server went away");
	assert.deepEqual(r.log, ["start", "close"]);
});

test("finishing waits for the words of what was just said, on an engine that hears on a server", async () => {
	const r = rig({
		finish: async (say) => {
			say({ kind: "turn", text: "and push it" });
		},
	});
	await r.d.start();
	r.say({ kind: "turn", text: "fix the bug" });
	r.say({ kind: "partial", text: "and pu" });
	assert.equal(await r.d.finish(), "fix the bug and push it");
	assert.deepEqual(r.log, ["start", "finish", "close"]);
	assert.equal(r.last().phase, "off");
});

test("the end of the words heard so far that may still change is kept apart, and none once they are final", async () => {
	const r = rig();
	await r.d.start();
	r.say({ kind: "ready" });
	r.say({ kind: "partial", text: "run the test", tail: "test" });
	assert.deepEqual([r.last().draft, r.last().tail], ["run the test", "test"]);
	r.say({ kind: "partial", text: "run the tests" });
	assert.equal(r.last().tail, "");
	r.say({ kind: "partial", text: "run the tests and", tail: "and" });
	r.say({ kind: "turn", text: "run the tests and push" });
	assert.deepEqual([r.last().text, r.last().draft, r.last().tail], ["run the tests and push", "", ""]);
});
