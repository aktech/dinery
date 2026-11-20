// The browser's side of voice mode: the microphone in, speech out. The
// sample work lives in voice-pcm.ts, where it is tested.

import { ios } from "./shell.ts";
import { micWords } from "./voice-start.ts";
import { Chunker, Resampler, pcm16ToFloat, rms } from "./voice-pcm.ts";
import type { Mic, Speaker } from "./voice-provider.ts";

/** The rate dined's speech arrives at. */
const SPEECH_RATE = 24000;

// Runs on the audio thread: hands the main thread about 1024 samples at a time.
const WORKLET = `
class DineMic extends AudioWorkletProcessor {
	constructor() { super(); this.buf = new Float32Array(1024); this.n = 0; }
	process(inputs) {
		const ch = inputs[0] && inputs[0][0];
		if (!ch) return true;
		for (let i = 0; i < ch.length; i++) {
			this.buf[this.n++] = ch[i];
			if (this.n === this.buf.length) { this.port.postMessage(this.buf.slice()); this.n = 0; }
		}
		return true;
	}
}
registerProcessor("dine-mic", DineMic);
`;

/** Audio contexts made inside the owner's tap (`primeAudio`), for the mic
 * and the speaker to take. iOS starts sound only from inside a tap, and a
 * context made after an await (voice may wait for its settings first)
 * stays suspended: it opens the mic and hears nothing, without an error. */
let primed: AudioContext[] = [];

/** Makes and resumes the mic's and the speaker's contexts. Call it first thing in the tap. */
export function primeAudio(): void {
	releaseAudio();
	if (typeof AudioContext === "undefined") return;
	primed = [new AudioContext(), new AudioContext()];
	for (const c of primed) void c.resume();
}

/** Closes the contexts nothing took. */
export function releaseAudio(): void {
	for (const c of primed) void c.close();
	primed = [];
}

/** A context made in the tap when there is one, else a new one. */
export function takeAudioContext(): AudioContext {
	const c = primed.shift();
	return c && c.state !== "closed" ? c : new AudioContext();
}

/** Opens the microphone and hands `onChunk` 80 ms pieces of 16 kHz PCM16.
 * Call it inside the tap, or after `primeAudio` in it. */
export function openMic(onChunk: (pcm: Uint8Array) => void): Promise<Mic> {
	const ctx = takeAudioContext();
	void ctx.resume();
	return wire(ctx, onChunk).catch((e) => {
		void ctx.close();
		throw new Error(micWords(e, { inApp: !!ios, microphone: !!navigator.mediaDevices?.getUserMedia }));
	});
}

async function wire(ctx: AudioContext, onChunk: (pcm: Uint8Array) => void): Promise<Mic> {
	const media = await navigator.mediaDevices.getUserMedia({
		audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 },
	});
	const stopTracks = () => media.getTracks().forEach((t) => t.stop());
	try {
		const resampler = new Resampler(ctx.sampleRate);
		const chunker = new Chunker();
		const take = (samples: Float32Array) => {
			for (const c of chunker.push(resampler.push(samples))) onChunk(c);
		};
		const src = ctx.createMediaStreamSource(media);
		// The level the waves follow, read off an analyser as each frame draws: always the latest sound.
		const analyser = ctx.createAnalyser();
		analyser.fftSize = 1024;
		const frame = new Float32Array(analyser.fftSize);
		src.connect(analyser);
		const node = await tap(ctx, take);
		src.connect(node);
		// A silent gain keeps the node pulling audio without the mic reaching the speakers.
		const mute = ctx.createGain();
		mute.gain.value = 0;
		node.connect(mute);
		mute.connect(ctx.destination);
		return {
			level: () => {
				analyser.getFloatTimeDomainData(frame);
				return rms(frame);
			},
			close() {
				stopTracks();
				src.disconnect();
				analyser.disconnect();
				node.disconnect();
				void ctx.close();
			},
		};
	} catch (e) {
		stopTracks();
		throw e;
	}
}

/** A node that hands the mic's samples to `take`: an AudioWorklet where the
 * browser has one and allows it, a ScriptProcessorNode otherwise. */
async function tap(ctx: AudioContext, take: (samples: Float32Array) => void): Promise<AudioNode> {
	if (ctx.audioWorklet) {
		const url = URL.createObjectURL(new Blob([WORKLET], { type: "application/javascript" }));
		try {
			await ctx.audioWorklet.addModule(url);
			const w = new AudioWorkletNode(ctx, "dine-mic", { channelCount: 1, channelCountMode: "explicit" });
			w.port.onmessage = (e: MessageEvent<Float32Array>) => take(e.data);
			return w;
		} catch {
			// The page's policy may refuse a worklet from a Blob URL; fall back.
		} finally {
			URL.revokeObjectURL(url);
		}
	}
	const p = ctx.createScriptProcessor(2048, 1, 1);
	p.onaudioprocess = (e) => take(new Float32Array(e.inputBuffer.getChannelData(0)));
	return p;
}

/** Plays speech: each pushed buffer starts where the last one ends. */
export class Player implements Speaker {
	private ctx: AudioContext;
	private onDone: (id: number) => void;
	private at = 0;
	private sources = new Set<AudioBufferSourceNode>();
	// Each id's latest buffer still to finish, and the ids with no more to come.
	private last = new Map<number, AudioBufferSourceNode>();
	private ended = new Set<number>();
	/** What is playing, for its level. */
	private meter: AnalyserNode;
	private buf = new Float32Array(1024);

	/** Make it inside the tap: iOS lets an AudioContext sound only from there. */
	constructor(onDone: (id: number) => void) {
		this.onDone = onDone;
		this.ctx = takeAudioContext();
		void this.ctx.resume();
		this.meter = this.ctx.createAnalyser();
		this.meter.fftSize = 1024;
		this.meter.connect(this.ctx.destination);
	}

	/** How loud the speech playing now is, 0 to 1. */
	level(): number {
		if (this.sources.size === 0) return 0;
		this.meter.getFloatTimeDomainData(this.buf);
		return rms(this.buf);
	}

	push(id: number, pcm: Uint8Array) {
		const samples = pcm16ToFloat(pcm);
		if (samples.length === 0) return;
		const buf = this.ctx.createBuffer(1, samples.length, SPEECH_RATE);
		buf.copyToChannel(samples, 0);
		const src = this.ctx.createBufferSource();
		src.buffer = buf;
		src.connect(this.meter);
		// A short lead after silence so the first word is not clipped.
		const start = Math.max(this.at, this.ctx.currentTime + 0.03);
		src.start(start);
		this.at = start + buf.duration;
		this.sources.add(src);
		this.last.set(id, src);
		src.onended = () => {
			this.sources.delete(src);
			if (this.last.get(id) !== src) return;
			this.last.delete(id);
			if (this.ended.has(id)) this.finish(id);
		};
	}

	end(id: number) {
		this.ended.add(id);
		if (!this.last.has(id)) this.finish(id);
	}

	stop() {
		for (const src of this.sources) {
			src.onended = null;
			src.stop();
			src.disconnect();
		}
		this.sources.clear();
		this.last.clear();
		this.ended.clear();
		this.at = 0;
	}

	playing() {
		return this.sources.size > 0;
	}

	close() {
		this.stop();
		void this.ctx.close();
	}

	private finish(id: number) {
		this.ended.delete(id);
		this.onDone(id);
	}
}
