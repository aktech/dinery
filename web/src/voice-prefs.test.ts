import { test } from "node:test";
import assert from "node:assert/strict";
import { byLanguage, decodePcm16, setTurnOptions, turnOptions, voiceFor, withAgent, withDefault, NO_PREFS } from "./voice-prefs.ts";

test("an agent's own voice wins, then the person's default, then the fleet's", () => {
	const prefs = { default_voice: "bella", agents: { "a-1": "adam" } };
	assert.equal(voiceFor(prefs, "a-1", "heart"), "adam");
	assert.equal(voiceFor(prefs, "a-2", "heart"), "bella");
	assert.equal(voiceFor(NO_PREFS, "a-1", "heart"), "heart");
	assert.equal(voiceFor(undefined, "a-1", "heart"), "heart");
});

test("choosing and clearing voices leaves the prefs it was given alone", () => {
	const start = { default_voice: null, agents: { "a-1": "adam" } };
	const set = withAgent(start, "a-2", "bella");
	assert.deepEqual(set.agents, { "a-1": "adam", "a-2": "bella" });
	assert.deepEqual(withAgent(set, "a-1", null).agents, { "a-2": "bella" });
	assert.deepEqual(start.agents, { "a-1": "adam" });
	assert.equal(withDefault(start, "heart").default_voice, "heart");
	assert.equal(withDefault(withDefault(start, "heart"), null).default_voice, null);
});

test("preview audio is little-endian 16-bit samples scaled to -1..1", () => {
	// 0, 16384 (0.5), -32768 (-1), 32767
	const bytes = new Uint8Array([0x00, 0x00, 0x00, 0x40, 0x00, 0x80, 0xff, 0x7f]);
	const b64 = btoa(String.fromCharCode(...bytes));
	const got = [...decodePcm16(b64)];
	assert.deepEqual(got.slice(0, 3), [0, 0.5, -1]);
	assert.ok(Math.abs(got[3] - 32767 / 32768) < 1e-6);
	// A stray last byte is not half a sample.
	assert.equal(decodePcm16(btoa("\x00\x00\x01")).length, 1);
});

test("voices group by the language their note names, those naming none first", () => {
	const voices = [
		{ id: "alba", name: "Alba", note: "warm, female" },
		{ id: "lola", name: "Lola", note: "Spanish" },
		{ id: "marius", name: "Marius" },
		{ id: "estelle", name: "Estelle", note: "female, French" },
		{ id: "rafael", name: "Rafael", note: "Portuguese, male" },
		{ id: "cosette", name: "Cosette", note: null },
	];
	assert.deepEqual(
		byLanguage(voices).map((g) => [g.language, g.voices.map((v) => v.id)]),
		[
			[null, ["alba", "marius", "cosette"]],
			["Spanish", ["lola"]],
			["French", ["estelle"]],
			["Portuguese", ["rafael"]],
		],
	);
	assert.deepEqual(byLanguage([]), []);
});

test("how turns end is kept on this device: a pause of 1.2 s by default, push-to-talk when chosen, the pause kept within 0.5 to 4 s", () => {
	const store = new Map<string, string>();
	(globalThis as any).localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
	try {
		assert.deepEqual(turnOptions(), { mode: "auto", pauseMs: 1200 });
		setTurnOptions({ mode: "push", pauseMs: 1800 });
		assert.deepEqual(turnOptions(), { mode: "push", pauseMs: 1800 });
		setTurnOptions({ mode: "auto", pauseMs: 100 });
		assert.deepEqual(turnOptions(), { mode: "auto", pauseMs: 500 });
		store.set("dine.voice.turns", "{not json");
		assert.deepEqual(turnOptions(), { mode: "auto", pauseMs: 1200 });
		store.set("dine.voice.turns", JSON.stringify({ mode: "shout", pauseMs: 99999 }));
		assert.deepEqual(turnOptions(), { mode: "auto", pauseMs: 4000 });
	} finally {
		delete (globalThis as any).localStorage;
	}
	assert.deepEqual(turnOptions(), { mode: "auto", pauseMs: 1200 }, "no storage: the defaults");
});
