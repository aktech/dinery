import { test } from "node:test";
import assert from "node:assert/strict";
import { Chunker, Resampler, pcm16ToFloat, rms } from "./voice-pcm.ts";

const ints = (b: Uint8Array) => [...new Int16Array(b.buffer, b.byteOffset, b.length / 2)];

test("48 kHz becomes 16 kHz little-endian PCM16, every third sample", () => {
	const r = new Resampler(48000);
	const out = r.push(Float32Array.from([0, 0.1, 0.2, 0.5, 0.6, 0.7, -1, -0.9, -0.8]));
	const half = Math.round(0.5 * 32767);
	assert.deepEqual([...out.subarray(2, 4)], [half & 0xff, half >> 8]);
	assert.deepEqual(ints(out), [0, half, -32768]);
});

test("44.1 kHz in uneven pieces gives the same samples as all at once", () => {
	const sine = Float32Array.from({ length: 44100 }, (_, i) => 0.8 * Math.sin((2 * Math.PI * 440 * i) / 44100));
	const whole = ints(new Resampler(44100).push(sine));
	const r = new Resampler(44100);
	const parts: number[] = [];
	for (let at = 0, k = 0; at < sine.length; k++) {
		const len = [128, 1, 0, 333, 2048][k % 5];
		parts.push(...ints(r.push(sine.subarray(at, at + len))));
		at += len;
	}
	assert.equal(whole.length, 16000);
	assert.equal(parts.length, whole.length);
	assert.ok(parts.every((s, i) => Math.abs(s - whole[i]) <= 1));
});

test("the chunker hands out exactly 2560-byte chunks, in order, keeping the rest", () => {
	const c = new Chunker();
	const bytes = Uint8Array.from({ length: 6000 }, (_, i) => i % 251);
	const got = [...c.push(bytes.subarray(0, 1000)), ...c.push(bytes.subarray(1000, 5200)), ...c.push(bytes.subarray(5200))];
	assert.deepEqual(
		got.map((g) => g.length),
		[2560, 2560],
	);
	assert.deepEqual([...got[0], ...got[1]], [...bytes.subarray(0, 5120)]);
	assert.equal(c.push(new Uint8Array(1680)).length, 1);
});

test("speech PCM16 becomes floats to play, read little-endian from any offset", () => {
	const buf = new Uint8Array([9, 0x00, 0x40, 0x00, 0x80, 0xff, 0x7f]);
	assert.deepEqual([...pcm16ToFloat(buf.subarray(1))], [0.5, -1, 32767 / 32768]);
	assert.equal(pcm16ToFloat(new Uint8Array(0)).length, 0);
});

test("rms is the loudness of a run of samples", () => {
	assert.equal(rms(new Float32Array(0)), 0);
	assert.equal(rms(Float32Array.from([0.5, -0.5, 0.5, -0.5])), 0.5);
	assert.ok(Math.abs(rms(Float32Array.from([1, 0])) - Math.SQRT1_2) < 1e-9);
});
