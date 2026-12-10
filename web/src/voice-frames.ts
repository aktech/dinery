// The voice stream's frames (dine-proto `voice::VoiceFrame`):
// [kind u8][len u32 big-endian][payload]. Up: microphone PCM and controls;
// down: what was heard, and speech audio tagged with its id.

/** What dined says on a voice stream. */
export type VoiceEvent =
	| { kind: "ready" }
	| { kind: "partial"; text: string; /** The end of `text` that may still change (dictation). */ tail?: string }
	| { kind: "start" }
	| { kind: "turn"; text: string }
	| { kind: "spoken"; id: number }
	/** Answers `finish`: the last words heard have come. */
	| { kind: "finished" }
	| { kind: "error"; message: string };

export type VoiceControl = { do: "speak"; id: number; text: string; voice?: string } | { do: "hush" } | { do: "finish" };

export type VoiceFrame =
	| { kind: "mic"; pcm: Uint8Array }
	| { kind: "control"; control: VoiceControl }
	| { kind: "event"; event: VoiceEvent }
	| { kind: "speech"; id: number; pcm: Uint8Array };

const KIND = { mic: 1, control: 2, event: 3, speech: 4 } as const;
const MAX = 256 * 1024;
const enc = new TextEncoder();
const dec = new TextDecoder();

export function encodeVoice(f: VoiceFrame): Uint8Array {
	let payload: Uint8Array;
	switch (f.kind) {
		case "mic":
			payload = f.pcm;
			break;
		case "control":
			payload = enc.encode(JSON.stringify(f.control));
			break;
		case "event":
			payload = enc.encode(JSON.stringify(f.event));
			break;
		case "speech":
			payload = new Uint8Array(4 + f.pcm.length);
			new DataView(payload.buffer).setUint32(0, f.id);
			payload.set(f.pcm, 4);
			break;
	}
	const out = new Uint8Array(5 + payload.length);
	out[0] = KIND[f.kind];
	new DataView(out.buffer).setUint32(1, payload.length);
	out.set(payload, 5);
	return out;
}

/** Reads voice frames from bytes that arrive in any pieces. */
export class VoiceDecoder {
	private buf = new Uint8Array(0);

	push(bytes: Uint8Array) {
		const b = new Uint8Array(this.buf.length + bytes.length);
		b.set(this.buf);
		b.set(bytes, this.buf.length);
		this.buf = b;
	}

	/** The next whole frame, or undefined until more bytes arrive. */
	next(): VoiceFrame | undefined {
		if (this.buf.length < 5) return undefined;
		const view = new DataView(this.buf.buffer, this.buf.byteOffset, this.buf.length);
		const kind = this.buf[0];
		const len = view.getUint32(1);
		if (kind < 1 || kind > 4 || len > MAX) throw new Error(`bad voice frame (kind ${kind}, ${len} bytes)`);
		if (this.buf.length < 5 + len) return undefined;
		const p = this.buf.slice(5, 5 + len);
		this.buf = this.buf.slice(5 + len);
		switch (kind) {
			case KIND.mic:
				return { kind: "mic", pcm: p };
			case KIND.control:
				return { kind: "control", control: JSON.parse(dec.decode(p)) };
			case KIND.event:
				return { kind: "event", event: JSON.parse(dec.decode(p)) };
			default:
				return { kind: "speech", id: new DataView(p.buffer).getUint32(0), pcm: p.subarray(4) };
		}
	}
}
