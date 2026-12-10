// The microphone's controls while it records, one set wherever dictation is offered: the agent screen's pill
// (composer.tsx) and every plain-language text field (dictate-field.tsx). Cancel throws the words away, the live waves
// follow the microphone's real level with the time beside them, Stop puts the words in, Send puts them in and sends.

import { useCallback, useEffect, useRef, useState } from "preact/hooks";
import type { Mic } from "./dictation-view";
import { LiveWords } from "./dictate-text";
import { Icon, toast } from "./ui";
import { VoiceWave } from "./voice-wave";
import "./mic.css";

/** Pressing a mic button leaves the keyboard where it is (in the field or the terminal). */
export const keepFocus = (e: PointerEvent) => e.preventDefault();

/** Whether `mic` is starting or recording. */
export const recording = (mic: Mic | null) => !!mic && (mic.state.phase === "starting" || mic.state.phase === "recording");

/** `mic` with the words heard so far shown through `show` as they are recognised (`next`, and `prev`, what it was
 * last given): Cancel takes them out again, Stop and Send put the final words in their place. A recording that stopped
 * on an error leaves its words. */
export function useLiveMic<M extends Mic | null>(mic: M, show: (next: string, prev: string) => void): M {
	const to = useRef(show);
	to.current = show;
	const live = useRef<LiveWords | null>(null);
	live.current ??= new LiveWords((next, prev) => to.current(next, prev));
	const words = mic && recording(mic) ? [mic.state.text, mic.state.draft].map((w) => w.trim()).filter(Boolean).join(" ") : null;
	useEffect(() => {
		if (words !== null) live.current!.heard(words);
	}, [words]);
	if (!mic) return mic;
	return {
		...mic,
		start() {
			live.current!.start();
			mic.start();
		},
		finish: () =>
			mic.finish().then((said) => {
				live.current!.end(said);
				return said;
			}),
		cancel() {
			mic.cancel();
			live.current!.end("");
		},
	} as M;
}

/** Says why dictation could not start or stopped, as a toast; the same reason again replaces it (ui.tsx toast). */
export function useMicError(mic: Mic | null) {
	const error = mic?.state.error ?? null;
	useEffect(() => {
		if (error) toast(`Could not dictate: ${error}`, "bad");
	}, [error]);
}

/** How long it has been recording, m:ss, ticking each second. */
function Elapsed({ since }: { since: number | null }) {
	const [, tick] = useState(0);
	useEffect(() => {
		const t = setInterval(() => tick((n) => n + 1), 1000);
		return () => clearInterval(t);
	}, []);
	const s = since === null ? 0 : Math.max(0, Math.floor((Date.now() - since) / 1000));
	return (
		<span class="pill-time" aria-hidden="true">
			{Math.floor(s / 60)}:{String(s % 60).padStart(2, "0")}
		</span>
	);
}

/** Cancel, the waves with the time, Stop and (with `onSend`) Send. `focusStop` puts the keyboard on Stop: the mic
 * button it was on is gone. */
export function MicRecording({ mic, onStop, onSend, focusStop }: { mic: Mic; onStop: () => void; onSend?: () => void; focusStop?: boolean }) {
	// One function for the waves' whole life: a new one would restart them on every render.
	const now = useRef(mic);
	now.current = mic;
	const levels = useCallback(() => ({ mic: now.current.level(), out: 0 }), []);
	const stop = useCallback((el: HTMLButtonElement | null) => {
		if (el && focusStop) el.focus();
	}, []);
	return (
		<>
			<button type="button" class="pill-btn" aria-label="Cancel recording" onPointerDown={keepFocus} onClick={() => mic.cancel()}>
				<Icon.close size={18} />
			</button>
			<span class="pill-wave" role="status" aria-label={mic.state.phase === "starting" ? "Starting the microphone" : "Recording"}>
				<VoiceWave phase="listening" levels={levels} />
				<Elapsed since={mic.state.since} />
			</span>
			<button type="button" ref={stop} class="pill-btn pill-stop" aria-label="Stop recording" onPointerDown={keepFocus} onClick={onStop}>
				<Icon.stop size={16} />
			</button>
			{onSend && (
				<button type="button" class="pill-btn pill-send" aria-label="Send" onPointerDown={keepFocus} onClick={onSend}>
					<Icon.sortUp size={16} />
				</button>
			)}
		</>
	);
}
