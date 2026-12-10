// The message bar's microphone (voice-dictation.ts): it records what the person says and turns it into text.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import { ios } from "./shell";
import type { MachineInfo, VoiceStatus } from "./types";
import { openMic, primeAudio, releaseAudio } from "./voice-audio.ts";
import { browserDictation, recognizes } from "./voice-browser.ts";
import { Dictation, type DictationState } from "./voice-dictation.ts";
import type { VoiceEngine } from "./voice-engine.ts";
import { providerEngine } from "./voice-provider.ts";
import { dictationChoice, speechErrorText, voiceBlocker, voicePlan } from "./voice-start.ts";

export interface Mic {
	state: DictationState;
	/** The microphone's level now (RMS, 0 to about 0.3), for the waves. */
	level(): number;
	/** Starts recording. Call it inside the tap: iOS starts sound only there. */
	start(): void;
	/** Stops at once (the bar goes back) and gives what was said once its last words are heard. */
	finish(): Promise<string>;
	/** Stops and throws away what was said. */
	cancel(): void;
}

const OFF: DictationState = { phase: "off", text: "", draft: "", tail: "", error: null, since: null };

/** The browser hears the words; the microphone is opened beside it only for its level. */
function metered(engine: VoiceEngine, onLevel: (f: () => number) => void): VoiceEngine {
	let close: (() => void) | null = null;
	return {
		...engine,
		async start(on) {
			await engine.start(on);
			const m = await openMic(() => {}).catch(() => null);
			if (m) {
				onLevel(() => m.level());
				close = () => m.close();
			}
		},
		close() {
			close?.();
			engine.close();
		},
	};
}

/** Dictation asked of `machine` (an agent's own, or the fleet's for a form): the fleet's speech server hears when one
 * is set up, else the browser's own speech recognition. */
export function useDictation(dine: Dine, machine: MachineInfo | null): Mic {
	const [state, setState] = useState<DictationState>(OFF);
	const status = useRef<VoiceStatus | null>(null);
	const current = useRef<Dictation | null>(null);
	const level = useRef<() => number>(() => 0);
	useEffect(() => {
		if (!machine) return;
		dine.request(machine, { op: "voice_get" }).then((r) => {
			if (r.result === "voice") status.current = r.voice;
		}, () => {});
	}, [machine?.id]);
	useEffect(() => () => current.current?.cancel(), []);
	const engine = async (): Promise<VoiceEngine> => {
		if (!machine) throw new Error("No machine is online to hear you");
		let s = status.current;
		if (!s) {
			const r = await dine.request(machine, { op: "voice_get" });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "voice") throw new Error("unexpected reply");
			s = status.current = r.voice;
		}
		const secure = globalThis.isSecureContext !== false;
		if (dictationChoice(s.settings, { secure, recognizes: recognizes(), inApp: !!ios }) === "browser") return metered(browserDictation(), (f) => (level.current = f));
		const plan = voicePlan(s.settings, machine.id, dine.controlPlane);
		const why = voiceBlocker({ secure, microphone: !!navigator.mediaDevices?.getUserMedia, hearsOnDevice: false, inApp: !!ios }, plan);
		if (why) throw new Error(why);
		const speech = dine.states.get(plan.machine)?.machine;
		if (!speech) throw new Error("The machine that talks to the speech servers is not in the fleet");
		const p = providerEngine({ open: () => dine.voice(speech, true), name: speech.name });
		level.current = () => p.levels().mic;
		return p;
	};
	const end = () => {
		current.current = null;
		level.current = () => 0;
		releaseAudio();
	};
	return {
		state,
		level: () => level.current(),
		start() {
			current.current?.cancel();
			// Before any await: iOS lets sound start only inside this tap.
			primeAudio();
			const d = new Dictation({
				engine,
				onState: (st) => {
					if (current.current !== d) return;
					if (st.phase === "error") end();
					setState(st.error ? { ...st, error: speechErrorText(inPlainWords(st.error, machine?.name ?? "the fleet"), machine?.name ?? "the fleet") } : st);
				},
			});
			current.current = d;
			void d.start();
		},
		finish() {
			const d = current.current;
			end();
			setState(OFF);
			return d?.finish() ?? Promise.resolve("");
		},
		cancel() {
			current.current?.cancel();
			end();
			setState(OFF);
		},
	};
}
