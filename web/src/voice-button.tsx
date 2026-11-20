// Voice on an agent page (docs/voice.md): the header's microphone button
// starts a spoken conversation with the agent, the menu beside it picks the
// voice, and the bar over the terminal shows what is heard, what dine is
// doing and which engine speaks. Click again or Escape stops.

import { useCallback, useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import type { Row } from "./model";
import type { VoicePrefs, VoiceStatus } from "./types";
import { Button, Icon } from "./ui";
import { browserEngine, hearsOnDevice } from "./voice-browser.ts";
import { ios } from "./shell";
import { openMic, primeAudio, releaseAudio } from "./voice-audio.ts";
import { providerEngine } from "./voice-provider.ts";
import { speakProgress, turnOptions, voiceFor } from "./voice-prefs.ts";
import { VoicePicker } from "./voice-picker";
import { VoiceSession, barHeading, type VoiceState } from "./voice-session.ts";
import type { TurnMode } from "./voice-turns.ts";
import { speakerName, speechErrorText, voiceBlocker, voiceEngine, voicePlan } from "./voice-start.ts";
import { VoiceWave, type Levels } from "./voice-wave";
import "./voice-button.css";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The microphone, echo-cancelled, only for its level: the browser hears
 * the words, so nothing of it goes to dined. */
const levelOnlyMic = () => openMic(() => {});

/** Why voice stopped, in plain words, or null while it works. */
export function voiceError(v: Voice): string | null {
	const s = v.state;
	return s?.error ? speechErrorText(s.error, v.speakVia || "This machine") : null;
}

export interface Voice {
	state: VoiceState | null;
	toggle(): void;
	/** The microphone's level and the speech playing, 0 to 1. */
	levels: Levels;
	/** The machine that speaks, for errors in plain words. */
	speakVia: string;
	/** Which engine and voice speak, and who hears, for the bar. */
	speaker: string;
	/** The person's voice choices changed (the picker saved them). */
	prefsSaved(prefs: VoicePrefs): void;
	/** How turns end in this session: after a pause, or push-to-talk. */
	mode: TurnMode;
	/** Sends the words heard so far now. */
	sendNow(): void;
	/** Push-to-talk: the talk button is held, and let go. */
	press(): void;
	release(): void;
}

/** Voice mode for `row`'s agent; `screen` reads its terminal as text and `press` types keys into it. */
export function useVoice(dine: Dine, row: Row, screen: () => string, press: (keys: string) => void): Voice {
	const [state, setState] = useState<VoiceState | null>(null);
	const meter = useRef<Levels>(() => ({ mic: 0, out: 0 }));
	const levels = useCallback<Levels>(() => meter.current(), []);
	const [speakVia, setSpeakVia] = useState("");
	const [speaker, setSpeaker] = useState("");
	/** Names the engine and the voice it speaks in now. */
	const label = useRef<() => string>(() => "");
	const session = useRef<VoiceSession | null>(null);
	const [mode, setMode] = useState<TurnMode>("auto");
	// Asked when the page opens, so the click starts sound with no wait (iOS
	// lets sound start only inside the tap).
	const status = useRef<VoiceStatus | null>(null);
	const machine = row.machine;
	useEffect(() => {
		dine.request(machine, { op: "voice_get" }).then((r) => {
			if (r.result === "voice") status.current = r.voice;
		}, () => {});
	}, [machine.id]);

	const stop = () => {
		releaseAudio();
		session.current?.close();
		session.current = null;
		setState(null);
	};

	const begin = async () => {
		let s = status.current;
		if (!s) {
			const r = await dine.request(machine, { op: "voice_get" });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "voice") throw new Error("unexpected reply");
			s = status.current = r.voice;
		}
		const plan = voicePlan(s.settings, machine.id, dine.controlPlane);
		// Say why up front, rather than fail somewhere below without a word.
		const why = voiceBlocker({ secure: globalThis.isSecureContext !== false, microphone: !!navigator.mediaDevices?.getUserMedia, hearsOnDevice: hearsOnDevice(), inApp: !!ios }, plan);
		if (why) throw new Error(why);
		// With the browser hearing and speaking, no machine is asked.
		const onDevice = plan.browserHears && plan.browserSpeaks;
		const speech = onDevice ? null : dine.states.get(plan.machine)?.machine;
		if (!onDevice && !speech) throw new Error("The machine that talks to the speech servers is not in the fleet");
		const via = speech?.name ?? "";
		const agent = row.agent.id;
		const fleetVoice = s.settings?.speak.voice ?? "";
		// The person's choice as it is now: the picker may change it mid-session.
		const voice = () => voiceFor(status.current?.prefs, agent, fleetVoice) || null;
		const ear = plan.browserHears;
		const api = s.settings!.speak.api;
		label.current = () => `${speakerName(api, voice() ?? fleetVoice, via)}${ear ? " · this browser hears" : ` · ${via} hears`}`;
		let server: ReturnType<typeof providerEngine> | null = null;
		const engine = voiceEngine(plan, {
			browser: (o) => browserEngine(globalThis as never, o),
			server: () => (server = providerEngine({ open: () => dine.voice(speech!), voice, mic: ear ? levelOnlyMic : undefined, name: label.current() })),
		});
		const levels = () => server?.levels() ?? { mic: 0, out: 0 };
		meter.current = levels;
		setSpeakVia(via);
		setSpeaker(label.current());
		const turns = turnOptions();
		const v = new VoiceSession({
			engine,
			async send(text) {
				const r = await dine.request(machine, { op: "send_message", agent, text });
				if (r.result === "error") throw new Error(r.message);
			},
			press,
			async answer(since) {
				const r = await dine.request(machine, { op: "agent_answer", agent, since_ms: since });
				return r.result === "agent_answer" ? r.text : null;
			},
			now: () => Date.now(),
			levels,
			speakProgress,
			// Settings changes take effect when voice next starts, as the bar shows.
			turns: () => turns,
			onState: (st) => {
				if (session.current === v) setState(st);
			},
		});
		v.setHandsFree(true);
		setMode(turns.mode);
		session.current = v;
		await v.start();
	};

	const toggle = () => {
		// After an error, the mic tries again rather than only closing the error.
		if (state?.phase === "error") stop();
		else if (session.current || state) return stop();
		// Before any await: iOS lets sound start only inside this tap.
		primeAudio();
		setState({ phase: "starting", draft: "", heard: "", handsFree: true, error: null, engine: "", sendAt: null, holding: false });
		begin().catch((e) => {
			releaseAudio();
			session.current?.close();
			session.current = null;
			setState({ phase: "error", draft: "", heard: "", handsFree: true, error: inPlainWords(message(e), machine.name), engine: "", sendAt: null, holding: false });
		});
	};

	// The agent's status and screen, for the session to follow its turn.
	const st = row.agent;
	useEffect(() => {
		session.current?.agent({ status: st.status, since: st.since, activity: st.activity, screen: screen() });
	}, [st.status.state, st.since, st.activity, state !== null]);
	useEffect(() => {
		if (!state) return;
		const t = setInterval(() => session.current?.agent({ status: row.agent.status, since: row.agent.since, activity: row.agent.activity, screen: screen() }), 500);
		return () => clearInterval(t);
	}, [state !== null, row]);

	// Escape stops voice; capture phase, so it works while the terminal has the keyboard.
	useEffect(() => {
		if (!state) return;
		const on = (e: KeyboardEvent) => {
			if (e.key !== "Escape") return;
			e.preventDefault();
			e.stopPropagation();
			stop();
		};
		window.addEventListener("keydown", on, true);
		return () => window.removeEventListener("keydown", on, true);
	}, [state !== null]);
	useEffect(() => () => session.current?.close(), []);
	const prefsSaved = (prefs: VoicePrefs) => {
		if (status.current) status.current = { ...status.current, prefs };
		if (session.current) setSpeaker(label.current());
	};
	return {
		state,
		toggle,
		levels,
		speakVia,
		speaker,
		prefsSaved,
		mode,
		sendNow: () => session.current?.sendDraft(),
		press: () => session.current?.press(),
		release: () => session.current?.release(),
	};
}

/** The mic that starts and stops voice, and next to it the menu that picks
 * the voice this agent speaks in, with a preview. */
export function VoiceButton({ v, dine, row }: { v: Voice; dine: Dine; row: Row }) {
	const on = v.state !== null;
	const [menu, setMenu] = useState(false);
	const wrap = useRef<HTMLSpanElement>(null);
	useEffect(() => {
		if (!menu) return;
		const away = (e: PointerEvent) => {
			if (!wrap.current?.contains(e.target as Node)) setMenu(false);
		};
		const key = (e: KeyboardEvent) => {
			if (e.key !== "Escape") return;
			e.stopPropagation();
			setMenu(false);
		};
		document.addEventListener("pointerdown", away);
		window.addEventListener("keydown", key, true);
		return () => {
			document.removeEventListener("pointerdown", away);
			window.removeEventListener("keydown", key, true);
		};
	}, [menu]);
	return (
		<span class="voice-group" ref={wrap}>
			<button class={`icon-btn voice-btn${on ? " on" : ""}`} aria-label={on ? "Stop voice" : "Voice"} title={on ? "Stop voice (Esc)" : "Talk to this agent"} aria-pressed={on} onClick={v.toggle}>
				<Icon.mic />
			</button>
			<button class="icon-btn voice-menu-btn" aria-label="Choose the voice" title="Choose the voice" aria-expanded={menu} aria-haspopup="dialog" onClick={() => setMenu(!menu)}>
				<Icon.chevronDown size={14} />
			</button>
			{menu && (
				<div class="voice-menu" role="dialog" aria-label="Voice for this agent">
					<VoicePicker dine={dine} machine={row.machine} agentId={row.agent.id} onSaved={v.prefsSaved} />
					{v.speaker && <p class="hint">Speaking now: {v.speaker}</p>}
				</div>
			)}
		</span>
	);
}

/** Over the bottom of the terminal while voice is on: the waves, what dine
 * is doing, the words heard and when they are sent, which engine speaks,
 * Send now, and in push-to-talk mode the button to hold while talking. */
export function VoiceBar({ v }: { v: Voice }) {
	const s = v.state;
	// The countdown to sending moves on its own: redrawn while it runs.
	const [, redraw] = useState(0);
	const counting = s?.sendAt != null;
	useEffect(() => {
		if (!counting) return;
		const t = setInterval(() => redraw((n) => n + 1), 200);
		return () => clearInterval(t);
	}, [counting]);
	if (!s) return null;
	const error = voiceError(v);
	const text = error ?? (s.draft || s.heard);
	const push = v.mode === "push";
	const hold = (e: PointerEvent) => {
		e.preventDefault();
		// Let go anywhere still counts as letting go.
		(e.currentTarget as Element).setPointerCapture?.(e.pointerId);
		v.press();
	};
	const holdKey = (e: KeyboardEvent) => {
		if (e.key !== " " && e.key !== "Enter") return;
		e.preventDefault();
		if (!e.repeat) v.press();
	};
	const letGoKey = (e: KeyboardEvent) => {
		if (e.key !== " " && e.key !== "Enter") return;
		e.preventDefault();
		v.release();
	};
	return (
		<div class={`voice-bar phase-${s.phase}${s.holding ? " holding" : ""}`} role="status" aria-live="polite">
			<VoiceWave phase={s.phase} levels={v.levels} />
			<div class="voice-words">
				<strong>{barHeading(s, v.mode, Date.now())}</strong>
				<span class={`voice-text${text ? "" : " empty"}`}>{text || (push ? "Hold the talk button while you speak" : "Say something")}</span>
				{(v.speaker || s.engine) && <small class="voice-engine">{v.speaker || s.engine}</small>}
			</div>
			{s.draft && !error && (
				<Button key="send" class="btn-quiet voice-send" icon={Icon.check} title="Send these words now" onClick={v.sendNow}>
					Send now
				</Button>
			)}
			{push && (
				<Button
					key="talk"
					class={`voice-talk${s.holding ? " on" : ""}`}
					icon={Icon.mic}
					aria-pressed={s.holding}
					title="Hold while you talk, let go to send (Space)"
					onPointerDown={hold}
					onPointerUp={v.release}
					onPointerCancel={v.release}
					onLostPointerCapture={v.release}
					onKeyDown={holdKey}
					onKeyUp={letGoKey}
					onContextMenu={(e) => e.preventDefault()}
				>
					{s.holding ? "Talking" : "Hold to talk"}
				</Button>
			)}
			<button class="icon-btn voice-stop" aria-label="Stop voice" title="Stop voice (Esc)" onClick={v.toggle}>
				<Icon.close size={16} />
			</button>
		</div>
	);
}
