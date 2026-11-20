import { test } from "node:test";
import assert from "node:assert/strict";
import { VoiceDecoder, encodeVoice } from "./voice-frames.ts";

test("frames are the bytes dined reads: kind, big-endian length, payload", () => {
	assert.deepEqual([...encodeVoice({ kind: "mic", pcm: new Uint8Array([1, 2]) })], [1, 0, 0, 0, 2, 1, 2]);
	const speak = encodeVoice({ kind: "control", control: { do: "speak", id: 3, text: "Hi." } });
	assert.equal(speak[0], 2);
	assert.equal(new TextDecoder().decode(speak.subarray(5)), '{"do":"speak","id":3,"text":"Hi."}');
});

test("events and speech from dined are read however the bytes arrive", () => {
	const ev = new TextEncoder().encode('{"kind":"partial","text":"run the"}');
	const bytes = new Uint8Array([3, 0, 0, 0, ev.length, ...ev, 4, 0, 0, 0, 6, 0, 0, 0, 9, 5, 6]);
	const d = new VoiceDecoder();
	const got = [];
	for (const b of bytes) {
		d.push(new Uint8Array([b]));
		for (let f = d.next(); f; f = d.next()) got.push(f);
	}
	assert.deepEqual(got[0], { kind: "event", event: { kind: "partial", text: "run the" } });
	assert.equal(got[1].kind, "speech");
	assert.equal(got[1].kind === "speech" && got[1].id, 9);
	assert.deepEqual(got[1].kind === "speech" && [...got[1].pcm], [5, 6]);
});
