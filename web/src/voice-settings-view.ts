// Settings > Connectors > Speech: the fleet's local speech engines, which
// one machine's dined reaches on its own network (docs/voice.md). What the
// card shows, what it checks and the voice_set it sends.

import type { MachineInfo, Request, VoiceCheck, VoiceSettings, VoiceStatus } from "./types";

export const DEFAULT_END_OF_TURN_MS = 500;
export const END_OF_TURN_MIN_MS = 200;
export const END_OF_TURN_MAX_MS = 2000;

/** Each engine kind, in plain words. */
/** How the owner is heard: a kind of server, or the browser itself. */
export type ListenKind = NonNullable<VoiceSettings["listen"]>["api"] | "browser";

export const LISTEN_APIS: { id: ListenKind; label: string }[] = [
	{ id: "browser", label: "In the browser, on the device (no server)" },
	{ id: "transcriptions", label: "OpenAI-compatible transcriptions (whisper.cpp, faster-whisper, Parakeet)" },
	{ id: "realtime", label: "OpenAI realtime transcription (speaches)" },
];
export const SPEAK_APIS: { id: VoiceSettings["speak"]["api"]; label: string }[] = [
	{ id: "browser", label: "In the browser, on the device (no server)" },
	{ id: "pocket_tts", label: "Pocket TTS" },
	{ id: "speech", label: "OpenAI-compatible speech (Kokoro, Piper via openedai-speech, XTTS, F5-TTS, Orpheus)" },
	{ id: "piper", label: "Piper's own server" },
];

/** The browser speaks on the device until an owner names a server: it needs nothing installed. */
const DEFAULT_SPEAK: VoiceSettings["speak"] = { api: "browser", url: "", model: "", voice: "" };

/** Whether a server speaks: the browser needs no address or voice. */
export const speaksOnServer = (api: VoiceSettings["speak"]["api"]) => api !== "browser";

/** Pocket TTS and the browser have no model to pick. */
export const takesModel = (api: VoiceSettings["speak"]["api"]) => api !== "pocket_tts" && api !== "browser";

/** The form's values; an empty language is none. */
export interface SpeechDraft {
	machine: string;
	listen: { api: ListenKind; url: string; model: string; language: string };
	speak: VoiceSettings["speak"];
	endOfTurnMs: number;
}

type SetRequest = Extract<Request, { op: "voice_set" }>;

export function speechStatusText(s: VoiceStatus): { tone: "ok" | "off"; text: string } {
	return s.settings ? { tone: "ok", text: "On" } : { tone: "off", text: "Not set up" };
}

/** What is kept, else the browser hearing and speaking, on `machine`. */
export function speechDraft(s: VoiceStatus, machine: string): SpeechDraft {
	const k = s.settings;
	return {
		machine: k?.machine ?? machine,
		listen: { api: k?.listen?.api ?? "browser", url: k?.listen?.url ?? "", model: k?.listen?.model ?? "", language: k?.listen?.language ?? "" },
		speak: k ? { ...k.speak } : { ...DEFAULT_SPEAK },
		endOfTurnMs: k?.end_of_turn_ms ?? DEFAULT_END_OF_TURN_MS,
	};
}

const octets = (h: string) => (/^\d+\.\d+\.\d+\.\d+$/.test(h) ? h.split(".").map(Number) : null);

/** Loopback, a private network (10/8, 172.16/12, 192.168/16, fd00::/8) or a .local or .lan name. */
function isLocalHost(host: string): boolean {
	const h = host.toLowerCase();
	if (h === "localhost" || h.endsWith(".local") || h.endsWith(".lan")) return true;
	if (h.startsWith("[")) return h === "[::1]" || /^\[fd[0-9a-f]{0,2}:/.test(h);
	const o = octets(h);
	if (!o) return false;
	return o[0] === 127 || o[0] === 10 || (o[0] === 172 && o[1] >= 16 && o[1] <= 31) || (o[0] === 192 && o[1] === 168);
}

/** Why `url` is not an engine on your own network, if it is not. */
export function localUrlProblem(url: string): string | null {
	let u: URL;
	try {
		u = new URL(url.trim());
	} catch {
		return "Give the engine's address, like http://10.0.0.20:8000/v1";
	}
	if (u.protocol !== "http:" && u.protocol !== "https:") return "The address starts with http:// or https://";
	if (!isLocalHost(u.hostname)) return "The engine must be on your own network: this machine, a private address (10.x, 172.16 to 31.x, 192.168.x, fd00::) or a .local or .lan name";
	return null;
}

/** What to fix before the form can be saved, if anything. */
export function speechProblem(d: SpeechDraft): string | null {
	if (!d.machine) return "Pick the machine that reaches the engines";
	if (d.listen.api !== "browser") {
		const listen = localUrlProblem(d.listen.url);
		if (listen) return `Speech to text: ${listen}`;
		if (!d.listen.model.trim()) return "Speech to text: give the model name";
	}
	if (!speaksOnServer(d.speak.api)) return null;
	const speak = localUrlProblem(d.speak.url);
	if (speak) return `Text to speech: ${speak}`;
	if (!d.speak.voice.trim()) return "Text to speech: give the voice";
	return null;
}

export function speechSetRequest(d: SpeechDraft): SetRequest {
	return {
		op: "voice_set",
		settings: {
			machine: d.machine,
			listen: d.listen.api === "browser" ? null : { api: d.listen.api, url: d.listen.url.trim(), model: d.listen.model.trim(), language: d.listen.language.trim() || null },
			speak: speaksOnServer(d.speak.api)
				? { api: d.speak.api, url: d.speak.url.trim(), model: takesModel(d.speak.api) ? d.speak.model.trim() : "", voice: d.speak.voice.trim() }
				: { ...DEFAULT_SPEAK },
			end_of_turn_ms: d.endOfTurnMs,
		},
	};
}

/** Turns speech off. */
export function speechOffRequest(): SetRequest {
	return { op: "voice_set", settings: null };
}

/** The machines to pick from, with the kept one added when the fleet no longer lists it. */
export function machineChoices(machines: MachineInfo[], current: string): { id: string; name: string }[] {
	const list = machines.map((m) => ({ id: m.id, name: m.name }));
	return !current || list.some((m) => m.id === current) ? list : [...list, { id: current, name: current }];
}

const secs = (ms: number) => `${Math.round(ms / 100) / 10} s`;

/** A check's timings, as sentences. */
export function checkText(c: VoiceCheck): string {
	const said = `First audio after ${c.speak_first_ms} ms; all ${secs(c.audio_ms)} of it after ${c.speak_total_ms} ms.`;
	if (c.heard == null) return said;
	const heard = c.heard.trim();
	return heard ? `${said} Heard back in ${c.listen_ms} ms: "${heard}"` : `${said} Heard back nothing in ${c.listen_ms} ms.`;
}
