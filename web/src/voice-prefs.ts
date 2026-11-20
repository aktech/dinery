// Which voice speaks to a person (docs/voice.md): their default and one per
// agent if they like, kept on the control plane so every device of theirs
// gets it. The voices are the local speech engine's own.

import type { VoicePrefs } from "./types";
import { DEFAULT_TURN, type TurnOptions } from "./voice-turns.ts";

/** The speech engine's sample rate for previews and speech. */
export const PREVIEW_RATE = 24_000;

export const NO_PREFS: VoicePrefs = { default_voice: null, agents: {} };

/** The voice for `agentId`: its own, else the person's default, else the fleet's. */
export function voiceFor(prefs: VoicePrefs | undefined, agentId: string, fleetDefault: string): string {
	return prefs?.agents[agentId] ?? prefs?.default_voice ?? fleetDefault;
}

/** `prefs` with the person's default set, or cleared with null. */
export function withDefault(prefs: VoicePrefs, voice: string | null): VoicePrefs {
	return { ...prefs, default_voice: voice };
}

/** `prefs` with `agentId`'s voice set, or cleared with null. */
export function withAgent(prefs: VoicePrefs, agentId: string, voice: string | null): VoicePrefs {
	const agents = { ...prefs.agents };
	if (voice === null) delete agents[agentId];
	else agents[agentId] = voice;
	return { ...prefs, agents };
}

/** Base64 16-bit little-endian mono PCM as samples from -1 to 1. */
export function decodePcm16(b64: string): Float32Array<ArrayBuffer> {
	const bin = atob(b64);
	const out = new Float32Array(bin.length >> 1);
	for (let i = 0; i < out.length; i++) {
		const v = bin.charCodeAt(2 * i) | (bin.charCodeAt(2 * i + 1) << 8);
		out[i] = (v >= 0x8000 ? v - 0x10000 : v) / 32768;
	}
	return out;
}

/** Languages a voice's note may name; a voice whose note names none speaks the engine's main one. */
const LANGUAGES = ["English", "French", "Italian", "Spanish", "German", "Portuguese", "Dutch", "Japanese", "Chinese", "Hindi", "Korean", "Russian", "Polish", "Arabic"];

/** The voices by the language their note names, those naming none first (`language` null). */
export function byLanguage<V extends { note?: string | null }>(voices: V[]): { language: string | null; voices: V[] }[] {
	const groups = new Map<string | null, V[]>([[null, []]]);
	for (const v of voices) {
		const words = (v.note ?? "").split(/[^A-Za-z]+/);
		const language = LANGUAGES.find((l) => words.includes(l)) ?? null;
		groups.set(language, [...(groups.get(language) ?? []), v]);
	}
	return [...groups].filter(([, vs]) => vs.length > 0).map(([language, voices]) => ({ language, voices }));
}

const PROGRESS_KEY = "dine.voice.progress";

/** Whether dine says now and then what the agent is doing (Settings >
 * Voice, kept on this device); off unless turned on. */
export function speakProgress(): boolean {
	try {
		return localStorage.getItem(PROGRESS_KEY) === "on";
	} catch {
		return false;
	}
}

export function setSpeakProgress(on: boolean) {
	try {
		localStorage.setItem(PROGRESS_KEY, on ? "on" : "off");
	} catch {}
}

const TURNS_KEY = "dine.voice.turns";

/** How the owner's turns end (Settings > Voice, kept on this device): after
 * a pause, 0.5 to 4 s long, or push-to-talk. */
export function turnOptions(): TurnOptions {
	let saved: Partial<TurnOptions> = {};
	try {
		saved = JSON.parse(localStorage.getItem(TURNS_KEY) ?? "{}") ?? {};
	} catch {}
	const pause = typeof saved.pauseMs === "number" && Number.isFinite(saved.pauseMs) ? saved.pauseMs : DEFAULT_TURN.pauseMs;
	return { mode: saved.mode === "push" ? "push" : "auto", pauseMs: Math.min(4000, Math.max(500, Math.round(pause))) };
}

export function setTurnOptions(o: TurnOptions) {
	try {
		localStorage.setItem(TURNS_KEY, JSON.stringify(o));
	} catch {}
}
