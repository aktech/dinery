// Under an agent's terminal, as Claude Code's own remote view has it: a small floating pill of round buttons, + (adding
// files and the other actions) and the microphone. The agent's own prompt in the terminal is the input; there is no
// text field here. The microphone records in place, as the Claude app's dictation: the pill turns into Cancel, live
// waves with the time, Stop and Send. The words are typed at the agent's prompt as they are recognised; Stop leaves
// them there for the person to edit and send with Enter, Send presses Enter, Cancel erases them.

import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { Icon } from "./ui";
import { useOnRouteChange } from "./route-change";
import type { Mic } from "./dictation-view";
import { retype } from "./dictate-text";
import { keepFocus, MicRecording, recording as isRecording, useLiveMic, useMicError } from "./mic";
import "./composer.css";

export interface PillAction {
	label: string;
	icon: (p: { size?: number }) => JSX.Element;
	run: () => void;
	disabled?: boolean;
}

export function ActionPill({ mic: heard, actions, type }: {
	/** Dictation, when the agent takes it. */
	mic: Mic | null;
	/** What + offers: adding files, and the like. */
	actions: PillAction[];
	/** Types keys at the agent's prompt; `done` gives the keyboard back to it. */
	type: (keys: string, done: boolean) => void;
}) {
	// The words are typed at the prompt as they are recognised, and corrected in place.
	const mic = useLiveMic(heard, (next, prev) => type(retype(prev, next), false));
	const [plus, setPlus] = useState(false);
	const wrap = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (!plus) return;
		const away = (e: PointerEvent) => !wrap.current?.contains(e.target as Node) && setPlus(false);
		const esc = (e: KeyboardEvent) => e.key === "Escape" && setPlus(false);
		document.addEventListener("pointerdown", away);
		window.addEventListener("keydown", esc);
		return () => {
			document.removeEventListener("pointerdown", away);
			window.removeEventListener("keydown", esc);
		};
	}, [plus]);
	useOnRouteChange(() => setPlus(false));
	const recording = isRecording(mic);
	// Leaving the screen throws a recording away.
	useEffect(() => () => mic?.cancel(), []);
	useMicError(mic);
	/** Ends the recording (back to + and the microphone at once), puts the final words in place of the live ones once
	 * its last words are heard, and with `enter` presses Enter. */
	const finish = (enter: boolean) => {
		void mic!.finish().then(() => type(enter ? "\r" : "", true));
	};
	return (
		<div class={`action-pill${recording ? " recording" : ""}`} ref={wrap}>
			{plus && (
				<div class="pill-actions" role="menu" aria-label="Add">
					{actions.map((a) => (
						<button
							key={a.label}
							type="button"
							role="menuitem"
							disabled={a.disabled}
							onClick={() => {
								setPlus(false);
								a.run();
							}}
						>
							<a.icon size={16} />
							{a.label}
						</button>
					))}
				</div>
			)}
			{recording ? (
				<MicRecording mic={mic!} onStop={() => finish(false)} onSend={() => finish(true)} />
			) : (
				<>
					<button type="button" class="pill-btn" aria-label="Add files and more" aria-expanded={plus} aria-haspopup="menu" disabled={actions.length === 0} onPointerDown={keepFocus} onClick={() => setPlus(!plus)}>
						<Icon.plus size={20} />
					</button>
					{mic && (
						<button type="button" class="pill-btn" aria-label="Dictate" onPointerDown={keepFocus} onClick={() => mic.start()}>
							<Icon.mic size={18} />
						</button>
					)}
				</>
			)}
		</div>
	);
}
