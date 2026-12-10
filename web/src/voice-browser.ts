// The browser's own engines as a VoiceEngine (docs/voice.md): what hears and
// speaks when no speech servers are set up. Nothing may leave the
// device: Chrome's default recognition sends the audio to Google, so this
// hears only with `processLocally` (Chrome 139+) and speaks only with voices
// the browser marks `localService`. Safari has no way to ask for on-device
// recognition, so it is not used there.

import type { EngineEvent, VoiceEngine } from "./voice-engine";

// Web Speech is not in TypeScript's DOM types, so these name the parts used.
type Results = ArrayLike<{ isFinal: boolean; 0: { transcript: string } }>;
interface Recognizer {
	continuous: boolean;
	interimResults: boolean;
	lang: string;
	processLocally: boolean;
	onstart: (() => void) | null;
	onend: (() => void) | null;
	onerror: ((e: { error: string }) => void) | null;
	onresult: ((e: { resultIndex: number; results: Results }) => void) | null;
	onspeechstart: (() => void) | null;
	start(): void;
	abort(): void;
}
type PackOptions = { langs: string[]; processLocally: true };
interface RecognizerClass {
	new (): Recognizer;
	prototype: object;
	available?: (o: PackOptions) => Promise<string>;
	install?: (o: PackOptions) => Promise<boolean>;
}
interface Voice {
	lang: string;
	localService: boolean;
	default: boolean;
}
interface Utterance {
	voice: Voice | null;
	onend: (() => void) | null;
	onerror: ((e: { error: string }) => void) | null;
}
interface Synth {
	speak(u: Utterance): void;
	cancel(): void;
	getVoices?: () => Voice[];
	addEventListener?: (type: "voiceschanged", fn: () => void) => void;
	removeEventListener?: (type: "voiceschanged", fn: () => void) => void;
}

/** The parts of `window` this engine uses, so tests can pass fakes. */
export interface SpeechWindow {
	SpeechRecognition?: unknown;
	webkitSpeechRecognition?: unknown;
	speechSynthesis?: unknown;
	SpeechSynthesisUtterance?: unknown;
	navigator?: { language?: string };
	setTimeout?: (fn: () => void, ms: number) => unknown;
	clearTimeout?: (t: never) => void;
}

const FIX = "set up your speech servers in Settings > Connectors.";
// How long start waits for the browser to list its voices.
const VOICES_MS = 1000;

/** The recognizer class, only when it can be told to stay on the device. */
function localRecognizer(win: SpeechWindow): RecognizerClass | undefined {
	const Rec = anyRecognizer(win);
	return Rec && "processLocally" in Rec.prototype && typeof Rec.available === "function" ? Rec : undefined;
}

/** The recognizer class of any kind: Chrome's default and Safari's may send the audio away to be recognized. */
function anyRecognizer(win: SpeechWindow): RecognizerClass | undefined {
	return (win.SpeechRecognition ?? win.webkitSpeechRecognition) as RecognizerClass | undefined;
}

/** Whether this browser can recognize speech at all, on the device or not. */
export function recognizes(win: SpeechWindow = globalThis as unknown as SpeechWindow): boolean {
	return !!anyRecognizer(win);
}

/** Whether this browser can recognize speech on the device. */
export function hearsOnDevice(win: SpeechWindow = globalThis as unknown as SpeechWindow): boolean {
	return !!localRecognizer(win);
}

/** A voice on the device, best for `lang`, or undefined. */
function localVoice(synth: Synth | undefined, lang: string): Voice | undefined {
	const local = (synth?.getVoices?.() ?? []).filter((v) => v.localService);
	const base = lang.split("-")[0];
	return (
		local.find((v) => v.lang === lang) ??
		local.find((v) => v.lang.split("-")[0] === base) ??
		local.find((v) => v.default) ??
		local[0]
	);
}

/** Null when this browser can both hear and speak on the device, else what
 * is missing and what to do, in plain words. Voices not listed yet are not
 * a gap: start waits for them. */
export function browserVoiceGap(win: SpeechWindow): string | null {
	const hear = !!localRecognizer(win);
	const synth = win.speechSynthesis as Synth | undefined;
	const listed = synth?.getVoices?.() ?? [];
	const speak = !!synth && (listed.length === 0 || listed.some((v) => v.localService));
	if (hear && speak) return null;
	const missing = !hear && !speak ? "recognize speech or speak" : !hear ? "recognize speech" : "speak";
	return `This browser cannot ${missing} on the device: ${FIX}`;
}

export const NO_DICTATION = "This browser has no built-in dictation; set up a speech server in Settings > Connectors > Speech";

/** What a recognition error code means, in plain words; `onDevice` false: dictation with any recognition. */
function errorText(code: string, lang: string, onDevice: boolean): string {
	if (!onDevice) {
		if (code === "not-allowed") return "Allow the microphone to dictate";
		if (code === "service-not-allowed" || code === "language-not-supported") return `This browser cannot recognize ${lang}; set up a speech server in Settings > Connectors > Speech`;
	}
	switch (code) {
		case "not-allowed":
			return "The microphone is blocked: allow it for this page in the browser's site settings.";
		case "audio-capture":
			return "No microphone was found, or another app is using it.";
		case "service-not-allowed":
		case "language-not-supported":
			return `This browser cannot recognize ${lang} on the device: ${FIX}`;
		default:
			return `Speech recognition stopped (${code}).`;
	}
}

/** Dictation with the browser's own recognition of any kind (Web Speech): it may send the audio away to be
 * recognized, as the browser's own dictation does. Hears only. */
export function browserDictation(win: SpeechWindow = globalThis as unknown as SpeechWindow): VoiceEngine {
	return browserEngine(win, { speak: false, onDevice: false });
}

/** Hears and speaks with the browser's own engines, on the device only
 * (`onDevice` false: hears with any recognition, see browserDictation).
 * Check browserVoiceGap first. */
export function browserEngine(win: SpeechWindow = globalThis as unknown as SpeechWindow, opts: { speak?: boolean; hear?: boolean; onDevice?: boolean } = {}): VoiceEngine {
	// Hear-only: another engine speaks, so no voice on the device is needed.
	const speaks = opts.speak ?? true;
	// Speak-only: a speech server hears, so no recognition on the device is needed.
	const hears = opts.hear ?? true;
	const onDevice = opts.onDevice ?? true;
	const synth = win.speechSynthesis as Synth;
	const Utter = win.SpeechSynthesisUtterance as new (text: string) => Utterance;
	const later = win.setTimeout ?? setTimeout;
	const cancel = (win.clearTimeout ?? clearTimeout) as (t: unknown) => void;
	const lang = win.navigator?.language ?? "en-US";
	let on: (e: EngineEvent) => void = () => {};
	let rec: Recognizer | undefined;
	let voice: Voice | undefined;
	let closed = false;
	let failed = false;
	// The piece being heard: whether it has started and its final words so
	// far. The session decides when the owner's turn ends (voice-turns.ts).
	let inTurn = false;
	let finals = "";
	// The words not final yet, as last heard.
	let interim = "";
	// Utterances not yet finished, by id.
	const queue = new Map<number, Utterance>();
	let nextId = 1;

	const begin = () => {
		if (inTurn) return;
		inTurn = true;
		on({ kind: "start" });
	};

	/** Ends the piece being heard with what is final of it. */
	const endPiece = () => {
		const text = finals;
		finals = "";
		interim = "";
		inTurn = false;
		on({ kind: "turn", text });
	};

	const heard = (e: { resultIndex: number; results: Results }) => {
		begin();
		interim = "";
		for (let i = e.resultIndex; i < e.results.length; i++) {
			const r = e.results[i];
			const text = r[0].transcript.trim();
			if (r.isFinal) finals = [finals, text].filter(Boolean).join(" ");
			else interim = [interim, text].filter(Boolean).join(" ");
		}
		on({ kind: "partial", text: [finals, interim].filter(Boolean).join(" ") });
		if (interim || !finals) return;
		endPiece();
	};

	/** Waits for the browser to list its voices, up to VOICES_MS. */
	const voicesListed = () =>
		new Promise<void>((resolve) => {
			const done = () => {
				synth.removeEventListener?.("voiceschanged", done);
				cancel(timer);
				resolve();
			};
			const timer = later(done, VOICES_MS);
			synth.addEventListener?.("voiceschanged", done);
		});

	return {
		name: "This browser (on device)",
		async start(handler) {
			// iOS lets a page speak only from inside the owner's tap, so this
			// comes before any await.
			voice = speaks ? localVoice(synth, lang) : undefined;
			if (voice) {
				const unlock = new Utter("");
				unlock.voice = voice;
				synth.speak(unlock);
			}
			on = handler;
			const Rec = !hears ? undefined : onDevice ? localRecognizer(win) : anyRecognizer(win);
			if (hears && !Rec) throw new Error(onDevice ? `This browser cannot recognize speech on the device: ${FIX}` : NO_DICTATION);
			if (speaks && !voice) {
				await voicesListed();
				voice = localVoice(synth, lang);
				if (!voice) throw new Error(`This browser cannot speak on the device: ${FIX}`);
			}
			if (!Rec) {
				on({ kind: "ready" });
				return;
			}
			if (onDevice) {
				const pack: PackOptions = { langs: [lang], processLocally: true };
				let state = await Rec.available!(pack);
				if (state === "downloadable" || state === "downloading") {
					state = (await Rec.install?.(pack).catch(() => false)) ? "available" : "unavailable";
				}
				if (state !== "available") throw new Error(`This browser cannot recognize ${lang} on the device: ${FIX}`);
				if (closed) return;
			}

			const r = new Rec();
			rec = r;
			if (onDevice) r.processLocally = true;
			r.continuous = true;
			r.interimResults = true;
			r.lang = lang;
			r.onresult = heard;
			r.onspeechstart = begin;
			await new Promise<void>((resolve, reject) => {
				let listening = false;
				r.onstart = () => {
					if (listening) return;
					listening = true;
					on({ kind: "ready" });
					resolve();
				};
				r.onerror = (e) => {
					// Chrome reports silence and its own stops as errors; the
					// restart on end covers them.
					if (e.error === "no-speech" || e.error === "aborted") return;
					failed = true;
					const message = errorText(e.error, lang, onDevice);
					if (listening) on({ kind: "error", message });
					else reject(new Error(message));
				};
				// Chrome stops listening after a silence; listen again. Words
				// it had not made final are gone from the next session: give them now.
				r.onend = () => {
					if (closed || failed) return;
					if (interim) {
						finals = [finals, interim].filter(Boolean).join(" ");
						endPiece();
					}
					try {
						r.start();
					} catch (err) {
						failed = true;
						on({ kind: "error", message: `Speech recognition stopped: ${(err as Error).message}` });
					}
				};
				r.start();
			});
		},
		speak(text) {
			const id = nextId++;
			voice ??= localVoice(synth, lang);
			if (!voice) {
				// Never speak with a voice that may send the text away.
				queueMicrotask(() => on({ kind: "spoken", id }));
				return id;
			}
			const u = new Utter(text);
			u.voice = voice;
			// Only utterances still queued report; hush drops the rest.
			u.onend = u.onerror = () => {
				if (queue.delete(id)) on({ kind: "spoken", id });
			};
			queue.set(id, u);
			synth.speak(u);
			return id;
		},
		hush() {
			queue.clear();
			synth.cancel();
		},
		speaking() {
			return queue.size > 0;
		},
		close() {
			closed = true;
			rec?.abort();
			queue.clear();
			if (speaks) synth.cancel();
		},
	};
}
