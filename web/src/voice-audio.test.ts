import { test } from "node:test";
import assert from "node:assert/strict";

// A stand-in for the browser's AudioContext: records what was asked of it.
class FakeContext {
	static made: FakeContext[] = [];
	state = "suspended";
	resumed = false;
	constructor() {
		FakeContext.made.push(this);
	}
	resume() {
		this.resumed = true;
		this.state = "running";
		return Promise.resolve();
	}
	close() {
		this.state = "closed";
		return Promise.resolve();
	}
}
(globalThis as unknown as { AudioContext: unknown }).AudioContext = FakeContext;
const { primeAudio, releaseAudio, takeAudioContext } = await import("./voice-audio.ts");

test("contexts made inside the tap are the ones the mic and the speaker use later", () => {
	FakeContext.made = [];
	primeAudio();
	// Made and resumed at once, inside the tap: iOS starts no sound later.
	assert.equal(FakeContext.made.length, 2);
	assert.ok(FakeContext.made.every((c) => c.resumed));
	const [a, b] = FakeContext.made;
	assert.equal(takeAudioContext(), a);
	assert.equal(takeAudioContext(), b);
	// None left: a new one, as before.
	const c = takeAudioContext();
	assert.equal(FakeContext.made.length, 3);
	assert.ok(c !== a && c !== b);
});

test("contexts voice never used are closed", () => {
	FakeContext.made = [];
	primeAudio();
	releaseAudio();
	assert.ok(FakeContext.made.every((c) => c.state === "closed"));
	takeAudioContext();
	assert.equal(FakeContext.made.length, 3, "a closed one is never handed out");
});
