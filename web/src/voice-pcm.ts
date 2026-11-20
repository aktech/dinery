// Audio sample work for voice mode (docs/voice.md): the microphone's
// float samples become the 16 kHz PCM16 chunks dined sends on, and the
// speech dined sends down becomes floats to play.

/** 16 kHz, 16-bit, mono: what the voice stream carries up. */
export const MIC_RATE = 16000;
/** 80 ms of mic audio per piece sent to dined. */
export const CHUNK_BYTES = 2560;

/** Turns float samples at any rate into 16 kHz little-endian PCM16,
 * carrying its place across calls so a piece boundary is not heard. */
export class Resampler {
	private step: number;
	// Where the next output sample falls, in input samples from the start
	// of the next piece; -1 is the last sample of the piece before.
	private pos = 0;
	private prev = 0;

	constructor(inRate: number) {
		this.step = inRate / MIC_RATE;
	}

	push(input: Float32Array): Uint8Array {
		const n = input.length;
		const out: number[] = [];
		const at = (i: number) => (i < 0 ? this.prev : input[i]);
		while (this.pos <= n - 1) {
			const i = Math.floor(this.pos);
			const f = this.pos - i;
			out.push(f === 0 ? at(i) : at(i) * (1 - f) + at(i + 1) * f);
			this.pos += this.step;
		}
		this.pos -= n;
		if (n > 0) this.prev = input[n - 1];
		const bytes = new Uint8Array(out.length * 2);
		const view = new DataView(bytes.buffer);
		out.forEach((s, k) => {
			const c = Math.max(-1, Math.min(1, s));
			view.setInt16(k * 2, Math.round(c < 0 ? c * 32768 : c * 32767), true);
		});
		return bytes;
	}
}

/** Cuts a byte stream into pieces of exactly `size` bytes, holding the rest. */
export class Chunker {
	private size: number;
	private buf = new Uint8Array(0);

	constructor(size = CHUNK_BYTES) {
		this.size = size;
	}

	push(bytes: Uint8Array): Uint8Array[] {
		const b = new Uint8Array(this.buf.length + bytes.length);
		b.set(this.buf);
		b.set(bytes, this.buf.length);
		const out: Uint8Array[] = [];
		let at = 0;
		for (; at + this.size <= b.length; at += this.size) out.push(b.slice(at, at + this.size));
		this.buf = b.slice(at);
		return out;
	}
}

/** Little-endian PCM16 bytes as floats from -1 to 1, for playback. */
export function pcm16ToFloat(bytes: Uint8Array): Float32Array<ArrayBuffer> {
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
	const out = new Float32Array(bytes.length >> 1);
	for (let i = 0; i < out.length; i++) out[i] = view.getInt16(i * 2, true) / 32768;
	return out;
}

/** The loudness of `samples`: the root of their mean square, 0 when empty. */
export function rms(samples: Float32Array): number {
	if (samples.length === 0) return 0;
	let sum = 0;
	for (const s of samples) sum += s * s;
	return Math.sqrt(sum / samples.length);
}
