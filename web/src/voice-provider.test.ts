import { test } from "node:test";
import assert from "node:assert/strict";
import { providerEngine } from "./voice-provider.ts";
import { VoiceDecoder, encodeVoice, type VoiceFrame } from "./voice-frames.ts";
import type { EngineEvent } from "./voice-engine.ts";

/** A voice stream whose far end the test plays: `send` is what dined says. */
function fakeStream() {
	const inbox: (Uint8Array | undefined)[] = [];
	let wake: (() => void) | null = null;
	const up = new VoiceDecoder();
	const s = {
		sent: [] as VoiceFrame[],
		closed: false,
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
			s.closed = true;
			s.send(undefined);
		},
		free() {},
	};
	return s;
}

function fakeMic() {
	const m = { chunk: (_: Uint8Array) => {}, closed: false };
	const open = async (onChunk: (pcm: Uint8Array) => void) => {
		m.chunk = onChunk;
		return { level: () => 0.25, close: () => (m.closed = true) };
	};
	return { m, open };
}

/** A player that finishes an id the moment it is ended, unless held. */
function fakePlayer() {
	const p = {
		pushed: [] as [number, number[]][],
		ended: [] as number[],
		stopped: 0,
		closed: false,
		hold: false,
		done: (_: number) => {},
		finish(id: number) {
			p.done(id);
		},
	};
	const make = (onDone: (id: number) => void) => {
		p.done = onDone;
		return {
			push: (id: number, pcm: Uint8Array) => p.pushed.push([id, [...pcm]]),
			end: (id: number) => {
				p.ended.push(id);
				if (!p.hold) onDone(id);
			},
			stop: () => p.stopped++,
			playing: () => p.hold && p.pushed.length > 0 && p.stopped === 0,
			close: () => (p.closed = true),
		};
	};
	return { p, make };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

function setup(now = () => 0) {
	const stream = fakeStream();
	const mic = fakeMic();
	const player = fakePlayer();
	const events: EngineEvent[] = [];
	const engine = providerEngine({ open: async () => stream, mic: mic.open, player: player.make, now });
	return { stream, mic: mic.m, player: player.p, events, engine, on: (e: EngineEvent) => events.push(e) };
}

test("what dined hears reaches `on`, and the mic goes up", async () => {
	const t = setup();
	assert.equal(t.engine.name, "Local speech");
	await t.engine.start(t.on);
	t.stream.send({ kind: "event", event: { kind: "ready" } });
	t.stream.send({ kind: "event", event: { kind: "partial", text: "run the" } });
	t.stream.send({ kind: "event", event: { kind: "start" } });
	t.stream.send({ kind: "event", event: { kind: "turn", text: "run the tests" } });
	t.stream.send({ kind: "event", event: { kind: "error", message: "the speech server went away" } });
	await tick();
	assert.deepEqual(t.events, [
		{ kind: "ready" },
		{ kind: "partial", text: "run the" },
		{ kind: "start" },
		{ kind: "turn", text: "run the tests" },
		{ kind: "error", message: "the speech server went away" },
	]);
	t.mic.chunk(new Uint8Array([1, 2, 3]));
	await tick();
	assert.deepEqual(t.stream.sent, [{ kind: "mic", pcm: new Uint8Array([1, 2, 3]) }]);
});

test("speech plays as it arrives and is `spoken` only once playback ends", async () => {
	let clock = 1000;
	const t = setup(() => clock);
	t.player.hold = true;
	await t.engine.start(t.on);
	const a = t.engine.speak("Tests pass.");
	const b = t.engine.speak("Shall I push?");
	assert.notEqual(a, b);
	assert.equal(t.engine.speaking(), true);
	await tick();
	assert.deepEqual(t.stream.sent, [
		{ kind: "control", control: { do: "speak", id: a, text: "Tests pass." } },
		{ kind: "control", control: { do: "speak", id: b, text: "Shall I push?" } },
	]);
	clock = 1240;
	t.stream.send({ kind: "speech", id: a, pcm: new Uint8Array([1, 2]) });
	t.stream.send({ kind: "speech", id: a, pcm: new Uint8Array([3, 4]) });
	t.stream.send({ kind: "event", event: { kind: "spoken", id: a } });
	await tick();
	assert.deepEqual(t.player.pushed, [
		[a, [1, 2]],
		[a, [3, 4]],
	]);
	assert.deepEqual(t.player.ended, [a]);
	assert.deepEqual(t.events, [], "downloaded is not yet heard");
	t.player.finish(a);
	assert.deepEqual(t.events, [{ kind: "spoken", id: a }]);
	clock = 1500;
	t.stream.send({ kind: "speech", id: b, pcm: new Uint8Array([5, 6]) });
	t.stream.send({ kind: "event", event: { kind: "spoken", id: b } });
	await tick();
	t.player.finish(b);
	assert.deepEqual(t.engine.latency().firstAudioMs, [240, 500]);
	t.player.hold = false;
	t.player.pushed = [];
	assert.equal(t.engine.speaking(), false);
});

test("hush silences at once and drops what was still coming for older speech", async () => {
	const t = setup();
	t.player.hold = true;
	await t.engine.start(t.on);
	const a = t.engine.speak("A long answer.");
	t.stream.send({ kind: "speech", id: a, pcm: new Uint8Array([1, 2]) });
	await tick();
	t.engine.hush();
	assert.equal(t.player.stopped, 1);
	assert.equal(t.engine.speaking(), false);
	const b = t.engine.speak("Next.");
	t.stream.send({ kind: "speech", id: a, pcm: new Uint8Array([3, 4]) });
	t.stream.send({ kind: "event", event: { kind: "spoken", id: a } });
	t.stream.send({ kind: "speech", id: b, pcm: new Uint8Array([5, 6]) });
	await tick();
	assert.deepEqual(
		t.stream.sent.map((f) => f.kind === "control" && f.control.do),
		["speak", "hush", "speak"],
	);
	assert.deepEqual(t.player.pushed, [
		[a, [1, 2]],
		[b, [5, 6]],
	]);
	assert.deepEqual(t.player.ended, []);
	assert.deepEqual(t.events, []);
});

test("a stream dined refuses rejects start with dined's reason and lets the mic go", async () => {
	const mic = fakeMic();
	const player = fakePlayer();
	const why = "voice is not set up: an owner sets the speech servers in Settings > Connectors";
	const engine = providerEngine({ open: async () => Promise.reject(new Error(why)), mic: mic.open, player: player.make });
	await assert.rejects(engine.start(() => {}), { message: why });
	assert.equal(mic.m.closed, true);
	assert.equal(player.p.closed, true);
});

test("a microphone that will not open rejects start and closes the stream", async () => {
	const stream = fakeStream();
	const engine = providerEngine({
		open: async () => stream,
		mic: async () => Promise.reject(new Error("Permission denied")),
		player: fakePlayer().make,
	});
	await assert.rejects(engine.start(() => {}), { message: "Permission denied" });
	assert.equal(stream.closed, true);
});

test("close lets the mic, the stream and the player go", async () => {
	const t = setup();
	await t.engine.start(t.on);
	t.engine.close();
	await tick();
	assert.equal(t.mic.closed, true);
	assert.equal(t.stream.closed, true);
	assert.equal(t.player.closed, true);
	assert.deepEqual(t.events, [], "closing on purpose is not an error");
});

test("a stream that ends by itself says so", async () => {
	const t = setup();
	await t.engine.start(t.on);
	t.stream.send(undefined);
	await tick();
	assert.equal(t.events.length, 1);
	assert.equal(t.events[0].kind, "error");
	assert.equal(t.mic.closed, true);
});

test("speak carries the chosen voice when there is one", async () => {
	const stream = fakeStream();
	let voice: string | null = null;
	const engine = providerEngine({ open: async () => stream, mic: fakeMic().open, player: fakePlayer().make, name: "Kokoro", voice: () => voice });
	assert.equal(engine.name, "Kokoro");
	await engine.start(() => {});
	const a = engine.speak("One.");
	voice = "af_heart";
	const b = engine.speak("Two.");
	await tick();
	assert.deepEqual(
		stream.sent.map((f) => f.kind === "control" && f.control),
		[
			{ do: "speak", id: a, text: "One." },
			{ do: "speak", id: b, text: "Two.", voice: "af_heart" },
		],
	);
});

test("finishing lets the microphone go, asks dined to end the turn, and waits for its last words", async () => {
	const t = setup();
	await t.engine.start(t.on);
	let done = false;
	const finished = t.engine.finish().then(() => (done = true));
	await tick();
	assert.ok(t.mic.closed, "nothing more is recorded");
	assert.deepEqual(t.stream.sent, [{ kind: "control", control: { do: "finish" } }]);
	t.stream.send({ kind: "event", event: { kind: "turn", text: "run the tests" } });
	await tick();
	assert.equal(done, false, "words can still come");
	t.stream.send({ kind: "event", event: { kind: "finished" } });
	await finished;
	assert.deepEqual(t.events, [{ kind: "turn", text: "run the tests" }]);
});

test("finishing gives up waiting when the stream ends or dined never answers", async (c) => {
	const t = setup();
	await t.engine.start(t.on);
	const ended = t.engine.finish();
	t.stream.send(undefined);
	await ended;
	c.mock.timers.enable({ apis: ["setTimeout"] });
	const u = setup();
	await u.engine.start(u.on);
	let done = false;
	const silent = u.engine.finish().then(() => (done = true));
	c.mock.timers.tick(2900);
	await Promise.resolve();
	assert.equal(done, false);
	c.mock.timers.tick(200);
	await silent;
});
