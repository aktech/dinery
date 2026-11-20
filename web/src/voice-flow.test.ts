// The Voice button's whole path with the default settings: the browser
// hears, the session sends the words as a message, and the agent's reply
// goes up the voice stream to be spoken by dined's speech server.
import { test } from "node:test";
import assert from "node:assert/strict";
import { providerEngine } from "./voice-provider.ts";
import { VoiceDecoder, encodeVoice, type VoiceFrame } from "./voice-frames.ts";
import { VoiceSession, type VoiceState } from "./voice-session.ts";
import { hybridEngine } from "./voice-start.ts";
import type { EngineEvent, VoiceEngine } from "./voice-engine.ts";

/** Turns end the moment their words are final: when turns end is tested in voice-turn-taking.test.ts. */
const INSTANT = () => ({ mode: "auto" as const, pauseMs: 0 });

const tick = () => new Promise((r) => setTimeout(r, 0));

function stream() {
	const inbox: (Uint8Array | undefined)[] = [];
	let wake: (() => void) | null = null;
	const up = new VoiceDecoder();
	const s = {
		sent: [] as VoiceFrame[],
		send(f: VoiceFrame | undefined) {
			inbox.push(f && encodeVoice(f));
			wake?.();
		},
		async read() {
			while (inbox.length === 0) await new Promise<void>((r) => (wake = r));
			return inbox.shift();
		},
		async write(b: Uint8Array) {
			up.push(b);
			for (let f = up.next(); f; f = up.next()) s.sent.push(f);
		},
		async close() {
			s.send(undefined);
		},
		free() {},
	};
	return s;
}

test("words the browser hears reach the agent, its prose reply is spoken, and talking stops it", async () => {
	let hear: (e: EngineEvent) => void = () => {};
	const ear: VoiceEngine = {
		name: "This browser (on device)",
		async start(on) {
			hear = on;
			on({ kind: "ready" });
		},
		speak: () => 0,
		hush() {},
		speaking: () => false,
		close() {},
	};
	const s = stream();
	let playing = false;
	let micOpened = false;
	const mouth = providerEngine({
		open: async () => s,
		voice: () => "alba",
		mic: async () => {
			micOpened = true;
			return { level: () => 0, close() {} };
		},
		player: () => ({ push: () => (playing = true), end() {}, stop: () => (playing = false), playing: () => playing, close() {} }),
	});
	const sent: string[] = [];
	const states: VoiceState[] = [];
	let now = 1000;
	const v = new VoiceSession({
		turns: INSTANT,
		engine: hybridEngine(ear, mouth),
		send: async (t) => void sent.push(t),
		press() {},
		answer: async () => "Done.\n```\nnpm test\n```\nAll 12 tests pass.",
		now: () => now,
		onState: (st) => states.push(st),
	});
	v.setHandsFree(true);
	await v.start();
	try {
	assert.equal(micOpened, true);
	hear({ kind: "partial", text: "run the" });
	assert.equal(states.at(-1)?.draft, "run the");
	hear({ kind: "turn", text: "run the tests" });
	await tick();
	assert.deepEqual(sent, ["run the tests"]);

	now = 2000;
	v.agent({ status: { state: "working" }, since: 2000, screen: "> run the tests\n" });
	now = 3000;
	v.agent({ status: { state: "idle" }, since: 3000, screen: "" });
	await tick();
	await tick();
	const said = s.sent.flatMap((f) => (f.kind === "control" && f.control.do === "speak" ? [f.control.text] : []));
	assert.ok(said.some((t) => t.includes("All 12 tests pass")), JSON.stringify(said));
	assert.ok(!said.some((t) => t.includes("npm test")), JSON.stringify(said));
	assert.ok(s.sent.every((f) => f.kind !== "control" || f.control.do !== "speak" || f.control.voice === "alba"));

	s.send({ kind: "speech", id: 1, pcm: new Uint8Array([0, 0]) });
	await tick();
	hear({ kind: "start" });
	await tick();
	assert.ok(s.sent.some((f) => f.kind === "control" && f.control.do === "hush"));
	} finally {
		v.close();
	}
});

test("the agent's speech played back into the hearing path is never sent to the agent", async () => {
	let hear: (e: EngineEvent) => void = () => {};
	const ear: VoiceEngine = {
		name: "This browser (on device)",
		async start(on) {
			hear = on;
		},
		speak: () => 0,
		hush() {},
		speaking: () => false,
		close() {},
	};
	const s = stream();
	let playing = false;
	const mouth = providerEngine({
		open: async () => s,
		// The microphone picks the speaker up, quieter than the playback after echo cancelling.
		mic: async () => ({ level: () => (playing ? 0.04 : 0), close() {} }),
		player: () => ({ push: () => (playing = true), end() {}, stop: () => (playing = false), playing: () => playing, close() {}, level: () => (playing ? 0.3 : 0) }),
	});
	const sent: string[] = [];
	let now = 1000;
	const v = new VoiceSession({
		turns: INSTANT,
		engine: hybridEngine(ear, mouth),
		send: async (t) => void sent.push(t),
		press() {},
		answer: async () => "The build is green. I pushed the fix to main.",
		now: () => now,
		onState() {},
		levels: () => mouth.levels(),
	});
	v.setHandsFree(true);
	await v.start();
	try {
		hear({ kind: "turn", text: "push the fix" });
		await tick();
		v.agent({ status: { state: "working" }, since: 2000, screen: "> push the fix\n" });
		now = 3000;
		v.agent({ status: { state: "idle" }, since: 3000, screen: "" });
		await tick();
		await tick();
		const spoken = s.sent.flatMap((f) => (f.kind === "control" && f.control.do === "speak" ? [f.control] : []));
		assert.ok(spoken.length > 0);
		// Each sentence plays and the microphone hears it, during playback and just after.
		for (const c of spoken) {
			s.send({ kind: "speech", id: c.id, pcm: new Uint8Array([0, 0]) });
			await tick();
			hear({ kind: "start" });
			hear({ kind: "partial", text: c.text.toLowerCase() });
			hear({ kind: "turn", text: c.text.toLowerCase() });
			now += 1000;
		}
		playing = false;
		s.send({ kind: "event", event: { kind: "spoken", id: spoken.at(-1)!.id } });
		await tick();
		now += 400;
		hear({ kind: "turn", text: "i pushed the fix to main" });
		now += 20_000;
		hear({ kind: "turn", text: "the build is green" });
		await tick();
		assert.deepEqual(sent, ["push the fix"]);
		assert.ok(!s.sent.some((f) => f.kind === "control" && f.control.do === "hush"), "an echo does not stop the speech");
	} finally {
		v.close();
	}
});
