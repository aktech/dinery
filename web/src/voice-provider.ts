// The speech provider's engine (docs/voice.md): the microphone goes up a
// voice stream to dined, and what dined hears and speaks comes back down.

import type { Tunnel } from "./transport";
import type { EngineEvent, VoiceEngine } from "./voice-engine";
import { Player, openMic } from "./voice-audio.ts";
import { VoiceDecoder, encodeVoice, type VoiceControl, type VoiceFrame } from "./voice-frames.ts";

export interface Mic {
	/** How loud the microphone is now, 0 to 1. */
	level(): number;
	/** Lets the microphone go. */
	close(): void;
}

export type OpenMic = (onChunk: (pcm: Uint8Array) => void) => Promise<Mic>;

/** Plays speech: buffers of one id back to back, then the next id. */
export interface Speaker {
	push(id: number, pcm: Uint8Array): void;
	/** No more audio comes for `id`; its done call follows once it is heard. */
	end(id: number): void;
	/** Silences everything at once. */
	stop(): void;
	playing(): boolean;
	/** How loud what plays now is, 0 to 1. */
	level?(): number;
	close(): void;
}

export interface ProviderDeps {
	/** Opens the voice stream to dined. */
	open: () => Promise<Tunnel>;
	/** Which engine this is, for the bar. */
	name?: string;
	/** The voice to speak in, or null for the server's own. */
	voice?: () => string | null;
	/** The microphone; the browser's by default. */
	mic?: OpenMic;
	/** What plays speech; an AudioContext by default. */
	player?: (onDone: (id: number) => void) => Speaker;
	/** Milliseconds now, for latency. */
	now?: () => number;
}

/** How long finish() waits for dined's last words: a turn's transcription, or an older dined that never answers. */
const FINISH_WAIT_MS = 3000;

export interface ProviderEngine extends VoiceEngine {
	finish(): Promise<void>;
	/** Milliseconds from each speak() to its first audio arriving. */
	latency(): { firstAudioMs: number[] };
	/** The microphone's level and the speech playing now, 0 to 1. */
	levels(): { mic: number; out: number };
}

export function providerEngine(deps: ProviderDeps): ProviderEngine {
	const now = deps.now ?? (() => performance.now());
	let stream: Tunnel | null = null;
	let mic: Mic | null = null;
	let player: Speaker | null = null;
	let on: (e: EngineEvent) => void = () => {};
	let sending: Promise<void> = Promise.resolve();
	let lastId = 0;
	let closed = false;
	// Resolves a finish() waiting for dined's `finished`.
	let finished: (() => void) | null = null;
	// Ids spoken but not yet heard to the end, with when they were asked
	// for, or null once their first audio came.
	const asked = new Map<number, number | null>();
	const firstAudioMs: number[] = [];

	const send = (f: VoiceFrame) => {
		const s = stream;
		if (!s || closed) return;
		// One write at a time; a broken stream shows up as the read ending.
		sending = sending.then(() => s.write(encodeVoice(f))).catch(() => {});
	};

	const done = (id: number) => {
		if (!asked.delete(id)) return;
		on({ kind: "spoken", id });
	};

	const heard = (f: VoiceFrame) => {
		if (f.kind === "speech") {
			if (!asked.has(f.id)) return;
			const at = asked.get(f.id);
			if (at != null) {
				firstAudioMs.push(now() - at);
				asked.set(f.id, null);
			}
			player?.push(f.id, f.pcm);
		} else if (f.kind === "event") {
			if (f.event.kind === "spoken") {
				if (asked.has(f.event.id)) player?.end(f.event.id);
			} else if (f.event.kind === "finished") finished?.();
			else on(f.event);
		}
	};

	const readAll = async (s: Tunnel) => {
		const dec = new VoiceDecoder();
		let why = "the voice stream to dined ended";
		try {
			for (let b = await s.read(); b; b = await s.read()) {
				dec.push(b);
				for (let f = dec.next(); f; f = dec.next()) heard(f);
			}
		} catch (e) {
			why = `the voice stream to dined broke: ${reason(e)}`;
		}
		s.free();
		finished?.();
		if (closed) return;
		engine.close();
		on({ kind: "error", message: why });
	};

	const engine: ProviderEngine = {
		name: deps.name ?? "Local speech",
		async start(listener) {
			on = listener;
			// Both make their AudioContext before any await: iOS only lets
			// sound start inside the tap that called start().
			player = (deps.player ?? ((d) => new Player(d)))(done);
			const early: Uint8Array[] = [];
			const micOpened = (deps.mic ?? openMic)((pcm) => (stream ? send({ kind: "mic", pcm }) : early.push(pcm)));
			const [s, m] = await Promise.allSettled([deps.open(), micOpened]);
			if (m.status === "fulfilled") mic = m.value;
			if (s.status === "fulfilled") stream = s.value;
			if (s.status === "rejected" || m.status === "rejected") {
				engine.close();
				throw new Error(reason(s.status === "rejected" ? s.reason : (m as PromiseRejectedResult).reason));
			}
			for (const pcm of early) send({ kind: "mic", pcm });
			void readAll(s.value);
		},
		speak(text) {
			const id = ++lastId;
			asked.set(id, now());
			const control: VoiceControl = { do: "speak", id, text };
			const voice = deps.voice?.();
			if (voice) control.voice = voice;
			send({ kind: "control", control });
			return id;
		},
		hush() {
			// Forgetting the ids drops whatever audio of theirs is still coming.
			asked.clear();
			player?.stop();
			send({ kind: "control", control: { do: "hush" } });
		},
		speaking() {
			return asked.size > 0 || (player?.playing() ?? false);
		},
		finish() {
			mic?.close();
			mic = null;
			return new Promise<void>((resolve) => {
				if (!stream || closed) return resolve();
				const done = () => {
					clearTimeout(timer);
					finished = null;
					resolve();
				};
				const timer = setTimeout(done, FINISH_WAIT_MS);
				finished = done;
				send({ kind: "control", control: { do: "finish" } });
			});
		},
		close() {
			finished?.();
			if (closed) return;
			closed = true;
			asked.clear();
			mic?.close();
			player?.close();
			void stream?.close().catch(() => {});
		},
		latency() {
			return { firstAudioMs: [...firstAudioMs] };
		},
		levels() {
			return { mic: mic?.level() ?? 0, out: player?.level?.() ?? 0 };
		},
	};
	return engine;
}

const reason = (e: unknown) => (e instanceof Error ? e.message : String(e));
