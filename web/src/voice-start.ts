// Starting voice mode on an agent page (docs/voice.md): which machine
// serves the voice stream, and which engine hears and which speaks. Out of
// the box the browser hears and speaks on the device, with no server.

import { NO_DICTATION } from "./voice-browser.ts";
import type { EngineEvent, VoiceEngine } from "./voice-engine";
import type { VoiceSettings } from "./types";

/** Which machine serves the voice stream and whether the browser hears
 * and speaks; throws when an owner turned voice off. Settings that name no
 * machine are served by the control plane, which sits on the owner's home
 * network: an agent's machine may be elsewhere and unable to reach the
 * speech server. */
export function voicePlan(s: VoiceSettings | null, agentMachine: string, controlPlane: string | null): { machine: string; browserHears: boolean; browserSpeaks: boolean } {
	if (!s) throw new Error("An owner turned voice off in Settings > Connectors > Speech");
	return { machine: s.machine || controlPlane || agentMachine, browserHears: s.listen == null, browserSpeaks: s.speak.api === "browser" };
}

/** The engine for `plan`: the browser for what it does, the speech server
 * (through dined) for the rest. Made only when needed, so with the browser
 * hearing and speaking no stream to dined opens. */
export function voiceEngine(
	plan: { browserHears: boolean; browserSpeaks: boolean },
	make: { browser: (o: { hear: boolean; speak: boolean }) => VoiceEngine; server: () => VoiceEngine },
): VoiceEngine {
	const { browserHears: hear, browserSpeaks: speak } = plan;
	if (hear && speak) return make.browser({ hear, speak });
	if (hear) return hybridEngine(make.browser({ hear, speak }), make.server());
	if (speak) return hybridEngine(make.server(), make.browser({ hear, speak }));
	return make.server();
}

/** Hears with `ear` and speaks with `mouth`. */
export function hybridEngine(ear: VoiceEngine, mouth: VoiceEngine): VoiceEngine {
	return {
		name: `${mouth.name} · ${ear.name} hears`,
		async start(on) {
			const fromEar = (e: EngineEvent) => e.kind !== "spoken" && on(e);
			const fromMouth = (e: EngineEvent) => (e.kind === "spoken" || e.kind === "error") && on(e);
			const [a, b] = await Promise.allSettled([ear.start(fromEar), mouth.start(fromMouth)]);
			if (a.status === "rejected" || b.status === "rejected") {
				ear.close();
				mouth.close();
				throw a.status === "rejected" ? a.reason : (b as PromiseRejectedResult).reason;
			}
		},
		speak: (text) => mouth.speak(text),
		hush: () => mouth.hush(),
		speaking: () => mouth.speaking(),
		close() {
			ear.close();
			mouth.close();
		},
	};
}

/** A speech-server error in plain words when `machine` could not connect to
 * it: which machine, which address and how to fix it; else `raw` as it is. */
export function speechErrorText(raw: string, machine: string): string {
	const url = /\((https?:\/\/[^)\s]+)\)/.exec(raw)?.[1];
	if (!url || !/connect/i.test(raw)) return raw;
	let where: string;
	let loopback: boolean;
	try {
		const u = new URL(url);
		where = u.port ? `${u.hostname}:${u.port}` : u.hostname;
		loopback = u.hostname === "localhost" || u.hostname === "[::1]" || u.hostname.startsWith("127.");
	} catch {
		return raw;
	}
	// On the machine itself there is no firewall to open: none is set up there.
	if (loopback) return `${machine} has no speech server at ${where}. Run scripts/speech/install.sh on ${machine} (docs/speech-services.md), or set the speech servers in Settings > Connectors > Speech.`;
	return `${machine} cannot reach the speech server at ${where}. Allow ${machine} through that server's firewall, or pick a machine on its network in Settings > Connectors > Speech.`;
}

export const SPEAKERS: Record<VoiceSettings["speak"]["api"], string> = { browser: "This browser", pocket_tts: "Pocket TTS", speech: "Speech server", piper: "Piper" };

/** Which engine speaks, in which voice, through which machine. */
export function speakerName(api: VoiceSettings["speak"]["api"], voice: string, machine: string): string {
	if (api === "browser") return `${SPEAKERS[api]}, on the device`;
	return `${SPEAKERS[api]} (${voice}) through ${machine}`;
}

/** What this device offers voice: a secure page, the microphone API,
 * speech recognized on the device (`hearsOnDevice`), and whether it is the
 * iPhone app (ios/), whose words differ from a browser's. */
export interface VoiceDevice {
	secure: boolean;
	microphone: boolean;
	hearsOnDevice: boolean;
	inApp: boolean;
}

/** A page opened without https gets no microphone. */
const noHttps = (inApp: boolean) => `${inApp ? "The dinery app" : "This browser"} opened this page without https, so it gets no microphone. Open the app over https, or use the dinery app.`;

/** Why voice cannot start on this device with this plan, in plain words; null when it can. */
export function voiceBlocker(d: VoiceDevice, plan: { browserHears: boolean }): string | null {
	if (!d.secure) return noHttps(d.inApp);
	if (!d.microphone) return `${d.inApp ? "The dinery app" : "This browser"} gives this page no microphone, so voice cannot hear you.`;
	if (plan.browserHears && !d.hearsOnDevice)
		return `${d.inApp ? "This iPhone" : "This browser"} cannot recognize speech by itself${d.inApp ? "" : " (Chrome 139 or later can)"}. Run any OpenAI-compatible speech server on your network (speaches, whisper.cpp server) and give its address in Settings > Connectors > Speech, like http://10.0.0.20:8000/v1; dine then hears you through it.`;
	return null;
}

/** Why the microphone did not open, from getUserMedia's error, in plain words. */
export function micWords(e: unknown, d: { inApp: boolean; microphone: boolean }): string {
	const name = (e as { name?: unknown } | null)?.name;
	if (name === "NotAllowedError")
		return d.inApp ? "the microphone is off for dinery: turn it on in the iPhone's Settings, dinery, Microphone" : "the microphone is blocked: allow it for this site in the browser's settings";
	if (name === "NotFoundError") return "no microphone was found";
	if (name === "NotReadableError") return "the microphone is in use by another app";
	if (!d.microphone) return d.inApp ? "the dinery app gives this page no microphone" : "this browser gives no microphone here (it needs https)";
	return `the microphone did not open: ${e instanceof Error ? e.message : String(e)}`;
}

/** Which engine dictates: the speech server when one is set up to hear, else the browser's own speech recognition.
 * Throws, in plain words, when neither can: a page without https, or a browser with no recognition (Firefox).
 * `recognizes`: the browser has SpeechRecognition at all, on the device or not. */
export function dictationChoice(s: VoiceSettings | null, d: { secure: boolean; recognizes: boolean; inApp: boolean }): "server" | "browser" {
	if (s?.listen) return "server";
	if (!d.secure) throw new Error(noHttps(d.inApp));
	if (!d.recognizes) throw new Error(NO_DICTATION);
	return "browser";
}
