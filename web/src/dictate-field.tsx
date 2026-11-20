// The microphone inside a plain-language text field (a prompt, instructions, the command bar's ask), as ChatGPT's and
// Claude's composer have it: one box, the text on top (growing with it, no resize grip) and a footer row under it with
// the field's own tools on the left and the mic on the right; while it records, Cancel, the live waves with the time,
// Stop and Send fill that row. Stop puts what was said in at the cursor (dictate-text.ts), Send does that and sends the
// form; nothing typed is replaced. It hears through the fleet's speech servers, as the agent screen's mic does.

import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { useDictation } from "./dictation-view";
import { insertSaid } from "./dictate-text";
import { keepFocus, MicRecording, recording as isRecording, useMicError } from "./mic";
import { Icon } from "./ui";
import "./dictate-field.css";

type Field = HTMLTextAreaElement | HTMLInputElement;

/** Boxes one text field (the textarea in `children`, with anything that goes under it, such as its attached files).
 * `foot` is the field's own tools, left of the mic in the footer row. `onValue` takes the field's text with the words
 * in; `onSend` sends what the field is for (by default its form is submitted; with neither there is no Send).
 * `disabled` hides the mic. */
export function Dictate({ dine, onValue, onSend, disabled, foot, children }: { dine: Dine; onValue: (v: string) => void; onSend?: () => void; disabled?: boolean; foot?: ComponentChildren; children: ComponentChildren }) {
	const wrap = useRef<HTMLDivElement>(null);
	const mic = useDictation(dine, dine.fleetMachine()?.machine ?? null);
	useMicError(mic);
	const on = isRecording(mic);
	const [byKey, setByKey] = useState(false);
	// Send runs once the words are in and the page has drawn them: the newest `onSend` then sees them.
	const send = useRef(onSend);
	send.current = onSend;
	const field = () => wrap.current?.querySelector<Field>("textarea, input") ?? null;
	// The box grows with the text, up to its CSS max-height, so it needs no resize grip.
	useLayoutEffect(() => {
		const f = wrap.current?.querySelector("textarea");
		if (!f) return;
		f.style.height = "auto";
		f.style.height = `${f.scrollHeight + f.offsetHeight - f.clientHeight}px`;
	});
	const [form, setForm] = useState(false);
	useEffect(() => setForm(!!field()?.form), []);
	const finish = (andSend: boolean) => {
		void mic.finish().then((said) => {
			const f = field();
			if (!f) return;
			const end = f.value.length;
			const r = insertSaid(f.value, f.selectionStart ?? end, f.selectionEnd ?? end, said);
			if (r.value !== f.value) onValue(r.value);
			requestAnimationFrame(() => {
				if (andSend) {
					if (send.current) send.current();
					else f.form?.requestSubmit();
					return;
				}
				f.focus();
				f.setSelectionRange(r.cursor, r.cursor);
			});
		});
	};
	return (
		<div
			ref={wrap}
			class={`dictate${on ? " recording" : ""}${disabled ? " off" : ""}`}
			onKeyDown={(e) => {
				// Escape stops a recording first; the next one closes what the field is in.
				if (e.key !== "Escape" || !on) return;
				e.preventDefault();
				e.stopPropagation();
				mic.cancel();
				field()?.focus();
			}}
		>
			{children}
			{(!disabled || foot) && (
				<div class="dictate-foot">
					{foot && <div class="dictate-tools">{foot}</div>}
					{!disabled && (
						<div class="dictate-mic">
							{on ? (
								<MicRecording mic={mic} focusStop={byKey} onStop={() => finish(false)} onSend={onSend || form ? () => finish(true) : undefined} />
							) : (
								<button
									type="button"
									class="pill-btn"
									aria-label="Dictate"
									title="Dictate"
									onPointerDown={keepFocus}
									onClick={(e) => {
										// A click from the keyboard has no pointer: the keyboard then goes to Stop.
										setByKey(e.detail === 0);
										mic.start();
									}}
								>
									<Icon.mic size={18} />
								</button>
							)}
						</div>
					)}
				</div>
			)}
		</div>
	);
}
