import { test } from "node:test";
import assert from "node:assert/strict";
import { demoVoiceTunnel } from "./demo-voice.ts";
import { encodeVoice, VoiceDecoder, type VoiceEvent } from "./voice-frames.ts";

test("the demo's speech server shows the words as they come, its newest word marked as one that may still change", async () => {
	const t = demoVoiceTunnel();
	const dec = new VoiceDecoder();
	const heard: VoiceEvent[] = [];
	const read = async () => {
		while (heard.length < 3) {
			const b = await t.read();
			if (!b) return;
			dec.push(b);
			for (let f = dec.next(); f; f = dec.next()) if (f.kind === "event" && f.event.kind !== "ready") heard.push(f.event);
		}
	};
	const reading = read();
	for (let i = 0; i < 18; i++) await t.write(encodeVoice({ kind: "mic", pcm: new Uint8Array(2560) }));
	await reading;
	await t.close();
	assert.deepEqual(heard.slice(0, 3), [
		{ kind: "partial", text: "run", tail: "run" },
		{ kind: "partial", text: "run the", tail: "the" },
		{ kind: "turn", text: "run the tests" },
	]);
});
