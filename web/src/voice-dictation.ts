// Dictation (docs/voice.md): the message bar's microphone records what the person says and turns it into text. Stop
// puts the text in the box to edit, Send sends it at once, Cancel throws it away. It only listens, through the same
// engines voice mode uses (the owner's speech servers, or the browser's on-device recognition), and never speaks.

import type { EngineEvent, VoiceEngine } from "./voice-engine.ts";

export interface DictationState {
	phase: "off" | "starting" | "recording" | "error";
	/** The finished stretches heard so far. */
	text: string;
	/** Words still being heard. */
	draft: string;
	/** The end of `draft` that may still change; empty when the engine does not say. */
	tail: string;
	/** Why it stopped, in plain words. */
	error: string | null;
	/** When recording started (ms), for its timer; null while off. */
	since: number | null;
}

const OFF: DictationState = { phase: "off", text: "", draft: "", tail: "", error: null, since: null };

const join = (...parts: string[]) => parts.map((p) => p.trim()).filter(Boolean).join(" ");

export class Dictation {
	private engine: VoiceEngine | null = null;
	private state: DictationState = OFF;
	private deps: { engine: () => VoiceEngine | Promise<VoiceEngine>; onState: (s: DictationState) => void; now?: () => number };

	constructor(deps: Dictation["deps"]) {
		this.deps = deps;
	}

	private set(s: DictationState) {
		this.state = s;
		this.deps.onState(s);
	}

	private release() {
		const e = this.engine;
		this.engine = null;
		e?.close();
	}

	private fail(message: string) {
		this.release();
		this.set({ ...OFF, phase: "error", error: message });
	}

	async start() {
		this.release();
		this.set({ ...OFF, phase: "starting", since: (this.deps.now ?? Date.now)() });
		let engine: VoiceEngine;
		try {
			engine = await this.deps.engine();
		} catch (e) {
			return this.set({ ...OFF, phase: "error", error: e instanceof Error ? e.message : String(e) });
		}
		if (this.state.phase !== "starting") return engine.close();
		this.engine = engine;
		try {
			await engine.start((e) => this.engine === engine && this.heard(e));
		} catch (e) {
			if (this.engine === engine) this.fail(e instanceof Error ? e.message : String(e));
		}
	}

	private heard(e: EngineEvent) {
		const s = this.state;
		if (e.kind === "ready") this.set({ ...s, phase: "recording" });
		else if (e.kind === "partial") this.set({ ...s, phase: "recording", draft: e.text, tail: e.tail ?? "" });
		else if (e.kind === "turn") this.set({ ...s, phase: "recording", text: join(s.text, e.text), draft: "", tail: "" });
		else if (e.kind === "error") this.fail(e.message);
	}

	/** Stops recording and gives everything heard: an engine that hears on a server is first given the time to send
	 * the words of what was said last; else the words still being heard are taken as they are. */
	async finish(): Promise<string> {
		const e = this.engine;
		if (e?.finish) await e.finish();
		if (this.engine !== e) return "";
		const text = join(this.state.text, this.state.draft);
		this.release();
		this.set(OFF);
		return text;
	}

	/** Stops recording and throws away what was heard. */
	cancel() {
		this.release();
		this.set(OFF);
	}
}
