// Voice mode's conversation with an agent (docs/voice.md): what the owner
// says becomes the agent's next message, and while the agent works dine
// speaks its progress and its sentences as they appear on screen. Talking
// over dine stops its speech at once. dine never types into an agent on
// its own: only the owner's words or the owner's Send reach it.

import type { EngineEvent, VoiceEngine } from "./voice-engine";
import type { AgentStatus } from "./types";
import { TurnTaker, type TurnOptions } from "./voice-turns.ts";
import { type Prompt, SpeechFeed, choiceFor, lastReplyLine, progressOf, promptFromScreen, replyFromScreen, spokenPrompt } from "./voice-text.ts";

export type VoicePhase = "starting" | "listening" | "hearing" | "sending" | "working" | "speaking" | "error";

/** What the voice bar shows. */
export type VoiceState = {
	phase: VoicePhase;
	/** The words being said now, or kept for the owner to review and send. */
	draft: string;
	/** The owner's last whole turn. */
	heard: string;
	/** Whether a turn is sent the moment it ends. */
	handsFree: boolean;
	error: string | null;
	/** Which engine hears and speaks. */
	engine: string;
	/** When the words heard are sent if the owner says nothing more
	 * (on the session's clock), or null. */
	sendAt: number | null;
	/** Push-to-talk: the talk button is held. */
	holding: boolean;
};

const PHASE: Record<VoicePhase, string> = {
	starting: "Starting",
	listening: "Listening",
	hearing: "Hearing you",
	sending: "Sending",
	working: "Agent working",
	speaking: "Speaking",
	error: "Voice stopped",
};

/** The bar's heading: what dine does, or what happens next to the
 * owner's words: the seconds until they are sent, or that letting go of
 * the talk button sends them. `now` is on the session's clock. */
export function barHeading(s: VoiceState, mode: TurnOptions["mode"], now: number): string {
	if (s.holding) return "Talking: let go to send";
	if (s.phase === "hearing" && s.sendAt !== null) return `Sending in ${Math.max(1, Math.ceil((s.sendAt - now) / 1000))}s`;
	if (mode === "push" && s.phase === "listening") return "Hold to talk";
	return PHASE[s.phase];
}

/** What the session knows of the agent, given on every change. */
export type AgentSnapshot = { status: AgentStatus; since?: number | null; activity?: string | null; screen: string };

export type VoiceDeps = {
	engine: VoiceEngine;
	/** Sends the owner's message to the agent (`send_message`). */
	send(text: string): Promise<void>;
	/** Types keys into the agent, to pick a choice of a menu it shows. */
	press(keys: string): void;
	/** The agent's reply from its harness's own record, written after
	 * `sinceMs`, or null when there is none. */
	answer(sinceMs: number): Promise<string | null>;
	now(): number;
	onState(s: VoiceState): void;
	/** Whether dine says now and then what the agent is doing; off when absent. */
	speakProgress?: () => boolean;
	/** The microphone's level and the speech playing now, 0 to 1: the owner
	 * stops dine's speech only by talking over its echo. Absent: any talk does. */
	levels?: () => { mic: number; out: number };
	/** How the owner's turns end; a pause of DEFAULT_PAUSE_MS when absent. */
	turns?: () => TurnOptions;
};

/** How long after dine's speech ends words heard may still be its echo. */
const ECHO_TAIL_MS = 1500;
/** How long what dine said is remembered, to drop it if it is heard back. */
const SAID_MS = 30_000;
/** The owner's voice must be this much louder than the playback, and above
 * BARGE_MIN, to stop dine's speech; the microphone's echo is quieter. */
const BARGE_RATIO = 1.2;
const BARGE_MIN = 0.05;

const words = (t: string) =>
	t
		.toLowerCase()
		.replace(/[^\p{L}\p{N}\s]/gu, " ")
		.split(/\s+/)
		.filter(Boolean);

/** Whether `heard` is dine's own speech come back: most of its words, in
 * order, inside something dine said (all of them for a short turn). */
export function isEcho(heard: string, said: string[]): boolean {
	const h = words(heard);
	if (h.length === 0) return false;
	const need = h.length < 3 ? h.length : Math.ceil(h.length * 0.7);
	for (const text of said) {
		const w = words(text);
		// The longest run of heard words found in a row in what was said.
		for (let i = 0; i < h.length; i++)
			for (let j = 0; j < w.length; j++) {
				let n = 0;
				while (i + n < h.length && j + n < w.length && h[i + n] === w[j + n]) n++;
				if (n >= need) return true;
			}
	}
	return false;
}

/** How far before the send to look in the harness's record, for clocks
 * that disagree a little. */
const RECORD_SLACK_MS = 5000;

/** The owner's message and the agent's turn on it. */
type Ask = {
	text: string;
	/** When it was sent, or a choice was last pressed. */
	at: number;
	/** When the message was sent. */
	sentAt: number;
	feed: SpeechFeed;
	/** The agent has started on it. */
	working: boolean;
	done: boolean;
	/** The reply on the last screen while the agent worked. */
	reply: string;
};

/** How long the agent may work in silence before dine says what it is doing. */
const QUIET_MS = 4000;
const TICK_MS = 500;

/** At most one progress line in this long: the owner hears replies, not narration. */
const PROGRESS_MS = 20_000;

/** What the agent is doing, in dine's own words: "Still working", with the
 * newest tool call on screen since the owner's message. Never the
 * harness's spinner or status text. */
function progressFrom(snap: AgentSnapshot, sent: string): string {
	const lines = snap.screen.split("\n");
	const key = sent.trim().replace(/\s+/g, " ").slice(0, 40);
	for (let i = lines.length - 1; i >= 0; i--) {
		if (key && lines[i].replace(/\s+/g, " ").includes(key)) break;
		const p = progressOf(lines[i]);
		if (p) return `Still working, ${p[0].toLowerCase()}${p.slice(1)}.`;
	}
	return "Still working.";
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

const join = (a: string, b: string) => [a.trim(), b.trim()].filter(Boolean).join(" ");

export class VoiceSession {
	private d: VoiceDeps;
	private s: VoiceState;
	private closed = false;
	/** Words kept for the owner to review before they are sent. */
	private kept = "";
	/** The owner changed the draft by hand. */
	private edited = false;
	/** The owner's last message, from when it was sent, and what of the
	 * agent's reply has been said. */
	private ask: Ask | null = null;
	/** The choices of the menu the agent waits on, while it waits. */
	private menu: Prompt["options"] | null = null;
	/** What was said of the agent's current wait, so it is said once. */
	private waitSaid: string | null = null;
	/** The question of that wait, to find the agent's answer after it on screen. */
	private question = "";
	/** When the owner's last turn ended. */
	private heardAt = 0;
	/** The agent's last screen and activity line while it worked. */
	private work: AgentSnapshot | null = null;
	/** The last progress said, and when. */
	private progressSaid: string | null = null;
	private progressAt = -Infinity;
	/** Since when nothing has been spoken or queued. */
	private quietSince = 0;
	private timer: ReturnType<typeof setInterval> | null = null;
	private heardToSent: number[] = [];
	/** What dine said lately, with when, to drop it if it is heard back. */
	private said: { text: string; at: number }[] = [];
	/** When dine's speech last played. */
	private spokeAt = -Infinity;
	/** The owner talked over dine and stopped it: their turn is theirs. */
	private barged = false;
	/** The message on its way, if any: one utterance is one message. */
	private sending: string | null = null;
	private textToSpeak: number[] = [];
	/** The owner's turn being heard, sent once they are done. */
	private turns: TurnTaker;
	/** Wakes the session when the turn being heard is due to end. */
	private wake: ReturnType<typeof setTimeout> | null = null;

	constructor(deps: VoiceDeps) {
		this.d = deps;
		this.turns = new TurnTaker(deps.now, deps.turns);
		this.s = { phase: "starting", draft: "", heard: "", handsFree: false, error: null, engine: deps.engine.name, sendAt: null, holding: false };
	}

	/** Opens the microphone and starts listening. */
	async start(): Promise<void> {
		this.set({});
		try {
			await this.d.engine.start((e) => this.event(e));
		} catch (e) {
			this.set({ phase: "error", error: message(e) });
			return;
		}
		if (this.closed) return;
		this.timer = setInterval(() => this.tick(), TICK_MS);
		this.set({ phase: "listening" });
	}

	setHandsFree(on: boolean) {
		this.set({ handsFree: on });
	}

	/** Ends listening and speech. */
	close() {
		this.closed = true;
		if (this.timer) clearInterval(this.timer);
		if (this.wake) clearTimeout(this.wake);
		this.d.engine.close();
	}

	private event(e: EngineEvent) {
		if (this.closed) return;
		switch (e.kind) {
			case "partial":
				// While dine speaks, words heard are its echo unless the owner talked over it.
				if (!this.turns.listening() || (this.d.engine.speaking() && !this.bargeIn())) break;
				this.turns.partial(e.text);
				this.hearing();
				break;
			case "start":
				if (!this.turns.listening() || (this.d.engine.speaking() && !this.bargeIn())) break;
				this.turns.start();
				this.hearing(true);
				break;
			case "turn":
				this.segment(e.text);
				break;
			case "error":
				this.set({ phase: "error", error: e.message });
				break;
			case "ready":
				if (this.s.phase === "starting") this.set({ phase: "listening" });
				break;
			case "spoken":
				this.quietSince = this.d.now();
				this.spokeAt = this.d.now();
				if (this.s.phase === "speaking") this.rest();
				this.endTurn();
				break;
		}
	}

	/** A piece of the owner's turn is final: kept for the turn, unless it is
	 * dine's own speech come back. */
	private segment(said: string) {
		if (!this.turns.listening()) return;
		const text = said.trim();
		if (text && this.echoed(text)) {
			this.turns.drop();
			if (this.turns.text()) return this.hearing();
			this.barged = false;
			this.rest();
			return;
		}
		if (text) this.turns.segment(text);
		else this.turns.drop();
		this.hearing();
	}

	/** The bar shows the turn heard so far and when it will be sent, and
	 * the session wakes then to send it. */
	private hearing(talking = false) {
		const heard = this.turns.text();
		const sendAt = this.turns.endsAt();
		if (this.wake) clearTimeout(this.wake);
		this.wake = sendAt === null ? null : setTimeout(() => this.endTurn(), Math.max(0, sendAt - this.d.now()));
		if (!heard) {
			const phase = talking ? "hearing" : this.s.phase === "hearing" ? "listening" : this.s.phase;
			this.set({ phase, draft: this.kept, sendAt: null });
			return;
		}
		// The countdown shows once the words are final: before, the engine may change them.
		this.set({ phase: "hearing", draft: join(this.kept, heard), sendAt: this.turns.unfinal() ? null : sendAt });
	}

	/** Sends the owner's turn once they are done talking and dine is quiet. */
	private endTurn() {
		if (this.closed || this.d.engine.speaking()) return;
		const t = this.turns.poll();
		if (!t) return;
		this.set({ sendAt: null });
		this.turn(t.text, t.lastAt);
	}

	/** Stops dine's speech when the owner talks over it: louder than the
	 * playback's echo. Returns whether it stopped. */
	private bargeIn(): boolean {
		const l = this.d.levels?.();
		if (l && l.mic < Math.max(BARGE_MIN, l.out * BARGE_RATIO)) return false;
		this.hush();
		this.barged = true;
		return true;
	}

	/** Stops dine's speech at once; its echo may still be heard just after. */
	private hush() {
		this.d.engine.hush();
		this.spokeAt = this.d.now();
	}

	/** Whether words heard now may be dine's own speech come back. */
	private echoed(text: string): boolean {
		const now = this.d.now();
		if (this.d.engine.speaking()) return true;
		if (!this.barged && now - this.spokeAt < ECHO_TAIL_MS) return true;
		this.said = this.said.filter((s) => now - s.at < SAID_MS);
		// A short answer to a menu dine read out names a choice it said.
		if (this.menu && words(text).length <= 3 && choiceFor(text, this.menu) !== null) return false;
		return isEcho(text, this.said.map((s) => s.text));
	}

	/** Back to what the bar shows between turns: speech playing, the agent
	 * at work on the owner's message, or listening. */
	private rest() {
		const phase = this.d.engine.speaking() ? "speaking" : this.ask && !this.ask.done ? "working" : "listening";
		this.set({ phase });
	}

	/** Push-to-talk: the owner holds the talk button. dine's speech stops;
	 * what they say until they let go is their turn. */
	press() {
		if (this.d.engine.speaking()) this.hush();
		this.barged = true;
		this.turns.press();
		this.set({ holding: true });
		this.hearing(true);
	}

	/** Push-to-talk: the owner let go; the turn is sent once its last words are in. */
	release() {
		if (!this.turns.holding()) return;
		this.turns.release();
		this.set({ holding: false });
		this.hearing();
		this.endTurn();
	}

	/** The owner changed the draft by hand: it waits for their Send. */
	editDraft(text: string) {
		this.kept = text;
		this.edited = true;
		this.set({ draft: text });
	}

	/** Sends the draft the owner reviewed, with whatever is heard of the
	 * turn under way: the owner's tap to send now. */
	sendDraft() {
		const t = this.turns.take();
		if (t) this.heardAt = t.lastAt;
		if (this.wake) clearTimeout(this.wake);
		const text = join(this.kept, t?.text ?? "");
		this.barged = false;
		this.set({ sendAt: null });
		this.kept = "";
		this.edited = false;
		this.set({ draft: "" });
		if (!text) return;
		// The owner's tap: dine stops talking to let the message go.
		if (this.d.engine.speaking()) this.hush();
		void this.deliver(text);
	}

	/** The owner's whole turn, `text`, ended; its last words came at `lastAt`. */
	private turn(text: string, lastAt: number) {
		this.barged = false;
		this.heardAt = lastAt;
		this.set({ heard: text });
		if (this.s.handsFree && !this.edited && !this.kept) {
			this.set({ draft: "" });
			void this.deliver(text);
			return;
		}
		this.kept = join(this.kept, text);
		this.set({ phase: "listening", draft: this.kept });
	}

	/** Gives the owner's words to the agent: the key of the menu choice
	 * they pick when it waits on a menu, else a message. */
	private async deliver(text: string) {
		// Never while dine speaks, and one message at a time.
		if (this.sending === text || this.d.engine.speaking()) return;
		const now = this.d.now();
		const key = this.menu ? choiceFor(text, this.menu) : null;
		if (key !== null) {
			this.d.press(key);
			this.menu = null;
			// The agent goes on with the same turn: keep what was said of it.
			const ask = this.ask && !this.ask.done ? this.ask : this.newAsk(this.question, now);
			this.ask = { ...ask, at: now, working: false };
			this.rest();
			return;
		}
		this.set({ phase: "sending", error: null });
		this.ask = this.newAsk(text, now);
		this.sending = text;
		try {
			await this.d.send(text);
		} catch (e) {
			this.ask = null;
			this.set({ phase: "error", error: message(e), draft: text });
			this.kept = text;
			return;
		} finally {
			this.sending = null;
		}
		this.heardToSent.push(this.d.now() - this.heardAt);
		this.rest();
	}

	private newAsk(text: string, at: number): Ask {
		this.work = null;
		this.progressSaid = null;
		this.quietSince = at;
		return { text, at, sentAt: at, feed: new SpeechFeed(), working: false, done: false, reply: "" };
	}

	/** The agent changed: its status, its activity line or its screen. */
	agent(snap: AgentSnapshot) {
		if (this.closed) return;
		const seen = this.d.now();
		const state = snap.status.state;
		if (state === "needs_input") {
			this.waiting(snap.screen, seen);
			return;
		}
		this.menu = null;
		this.waitSaid = null;
		const ask = this.ask;
		if (!ask || ask.done) return;
		if (state === "working" || (snap.since ?? 0) > ask.at) ask.working = true;
		if (!ask.working) return;
		if (state === "idle" || state === "exited") {
			ask.done = true;
			void this.finish(ask, snap.screen, seen);
			return;
		}
		if (state === "working") {
			ask.reply = replyFromScreen(snap.screen, ask.text);
			this.say(ask.feed.push(ask.reply, false), seen);
			this.work = snap;
			this.tick();
		}
	}

	/** Says what the agent is doing when nothing has been said for a
	 * while. start() runs it on a timer; tests call it by hand. */
	tick() {
		this.endTurn();
		const ask = this.ask;
		if (this.closed || !ask || ask.done || !this.work) return;
		const now = this.d.now();
		if (this.d.engine.speaking()) {
			this.quietSince = now;
			this.spokeAt = now;
			return;
		}
		if (!this.d.speakProgress?.()) return;
		if (now - this.quietSince < QUIET_MS || now - this.progressAt < PROGRESS_MS) return;
		const text = progressFrom(this.work, ask.text);
		if (text === this.progressSaid) return;
		this.progressSaid = text;
		this.progressAt = now;
		this.voice(text);
	}

	/** The agent waits on the owner: finish its sentences before the
	 * question, then say the question and its choices once. */
	private waiting(screen: string, seen: number) {
		const ask = this.ask;
		if (ask && !ask.done && ask.working && ask.reply) this.say(ask.feed.push(ask.reply, true), seen);
		const prompt = promptFromScreen(screen);
		this.menu = prompt?.options ?? null;
		this.question = prompt?.question ?? "";
		const words = prompt ? spokenPrompt(prompt) : lastReplyLine(screen);
		if (!words || words === this.waitSaid) return;
		this.waitSaid = words;
		// A wait with no menu whose last line was just said is not said again.
		if (!prompt && this.said.some((x) => x.text === words)) return;
		this.voice(words);
	}

	/** The last of the reply once the agent is done: the harness's own
	 * record of it when there is one, else what the screen shows. */
	private async finish(ask: Ask, screen: string, seen: number) {
		const record = await this.d.answer(ask.sentAt - RECORD_SLACK_MS).catch(() => null);
		if (this.closed || this.ask !== ask) return;
		this.say(ask.feed.push(record?.trim() ? record : replyFromScreen(screen, ask.text), true), seen);
		this.rest();
	}

	/** How quickly the conversation moves, for tuning. */
	metrics(): { heardToSentMs: number[]; textToSpeakMs: number[] } {
		return { heardToSentMs: [...this.heardToSent], textToSpeakMs: [...this.textToSpeak] };
	}

	/** Speaks the agent's `sentences` now; `seen` is when they first appeared. */
	private say(sentences: string[], seen: number) {
		for (const s of sentences) {
			this.voice(s);
			this.textToSpeak.push(this.d.now() - seen);
		}
	}

	/** Speaks `text` after what is queued. */
	private voice(text: string) {
		this.quietSince = this.d.now();
		this.said.push({ text, at: this.d.now() });
		this.d.engine.speak(text);
		if (this.s.phase !== "speaking") this.set({ phase: "speaking" });
	}

	private set(p: Partial<VoiceState>) {
		this.s = { ...this.s, ...p };
		this.d.onState(this.s);
	}
}
