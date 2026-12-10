// The demo's speech server (&speech=server): a voice stream that hears the browser's microphone and answers with
// words, so dictation runs end to end with no server. Each 80 ms of microphone audio moves the words on; every few
// words make a finished stretch.

import type { Tunnel } from "./transport";
import { encodeVoice, type VoiceEvent } from "./voice-frames.ts";

const SAID = ["run the tests", "then push the branch"];
/** Microphone chunks (80 ms each) per word heard. */
const PER_WORD = 6;

export function demoVoiceTunnel(): Tunnel {
	const out: Uint8Array[] = [];
	let wake: (() => void) | null = null;
	let closed = false;
	let chunks = 0;
	const send = (event: VoiceEvent) => {
		out.push(encodeVoice({ kind: "event", event }));
		wake?.();
	};
	setTimeout(() => send({ kind: "ready" }), 100);
	return {
		async read() {
			while (!out.length && !closed) await new Promise<void>((r) => (wake = r));
			wake = null;
			return out.shift();
		},
		async write(bytes) {
			if (closed || bytes[0] !== 1) return;
			chunks++;
			if (chunks % PER_WORD) return;
			const n = chunks / PER_WORD;
			let at = 0;
			for (const s of SAID) {
				const words = s.split(" ");
				if (n <= at + words.length) {
					const heard = words.slice(0, n - at).join(" ");
					// The newest word is the one that may still change, as a real server's dictation marks it.
					return send(n === at + words.length ? { kind: "turn", text: heard } : { kind: "partial", text: heard, tail: words[n - at - 1] });
				}
				at += words.length;
			}
		},
		async close() {
			closed = true;
			wake?.();
		},
		free() {},
	};
}
