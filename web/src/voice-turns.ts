// Turn-taking in voice mode (docs/voice.md): the engines hear the owner in
// pieces, a final result at each short pause, and the owner's turn ends only
// when they are done talking: a longer silence after the last words heard.
// Every piece of the turn is kept and the turn is given out once, whole.

/** The silence after the last words that ends a turn, by default. */
export const DEFAULT_PAUSE_MS = 1200;

/** How much longer words not yet final are waited for: the engine may
 * still change them, or may have lost them when it restarted. */
const UNFINAL_MS = 3000;

/** How much longer a turn that clearly goes on is waited for. */
const GOES_ON_MS = 1500;

/** Last words after which a sentence goes on. */
const GOES_ON = new Set("and or but so because then also plus the a an to of for with that which if um uh er".split(" "));

/** Whether `text` stops where a sentence clearly goes on: a trailing
 * comma or a word like "and". */
export function goesOn(text: string): boolean {
	const t = text.trim().toLowerCase();
	if (/[,:;]$|\.\.\.$|…$/.test(t)) return true;
	const last = t.replace(/[^\p{L}\p{N}\s']/gu, " ").trim().split(/\s+/).pop() ?? "";
	return GOES_ON.has(last);
}

/** How turns end: "auto" after a pause, "push" when the owner lets go of
 * the talk button. */
export type TurnMode = "auto" | "push";

export type TurnOptions = { mode: TurnMode; pauseMs: number };

export const DEFAULT_TURN: TurnOptions = { mode: "auto", pauseMs: DEFAULT_PAUSE_MS };

/** A turn that ended: its words, and when the last of them was heard. */
export type Turn = { text: string; lastAt: number };

const join = (a: string, b: string) => [a.trim(), b.trim()].filter(Boolean).join(" ");

/** How long after the talk button is let go the last words are waited
 * for: the engine gives them once it notices the silence. */
const RELEASE_MS = 3000;

export class TurnTaker {
	private opts: () => TurnOptions;
	private now: () => number;
	/** The final words of the turn so far. */
	private finals = "";
	/** The words of the piece being heard, not final yet. */
	private live = "";
	/** The turn's last final piece. */
	private last = "";
	/** When the owner was last heard. */
	private lastAt = 0;
	/** The engine heard the owner start a piece it has not finished. */
	private talking = false;
	/** Push-to-talk: the button is held. */
	private held = false;
	/** Push-to-talk: when the button was let go, while the turn is still out. */
	private releasedAt: number | null = null;

	constructor(now: () => number, opts: () => TurnOptions = () => DEFAULT_TURN) {
		this.now = now;
		this.opts = opts;
	}

	private push() {
		return this.opts().mode === "push";
	}

	/** Whether what is heard now belongs to a turn: always, except with
	 * push-to-talk outside a press and the wait after it. */
	listening(): boolean {
		return !this.push() || this.held || this.releasedAt !== null;
	}

	/** Push-to-talk: the button is held. */
	holding(): boolean {
		return this.held;
	}

	/** The owner started talking. */
	start(): boolean {
		if (!this.listening()) return false;
		this.talking = true;
		this.lastAt = this.now();
		return true;
	}

	/** The words of the piece being heard so far. */
	partial(text: string): boolean {
		if (!this.listening()) return false;
		this.live = text.trim();
		this.lastAt = this.now();
		return true;
	}

	/** The final words of a piece. */
	segment(text: string): boolean {
		if (!this.listening()) return false;
		// The same final words again are the engine repeating itself.
		if (text.trim() !== this.last) this.finals = join(this.finals, text);
		this.last = text.trim();
		this.live = "";
		this.talking = false;
		this.lastAt = this.now();
		return true;
	}

	/** The piece being heard is not the owner's (dine's echo): drop it. */
	drop() {
		this.live = "";
		this.talking = false;
	}

	/** Push-to-talk: the owner holds the button; a new turn starts. */
	press() {
		this.clear();
		this.held = true;
	}

	/** Push-to-talk: the owner let go; the turn ends once its last words are in. */
	release() {
		if (!this.held) return;
		this.held = false;
		this.releasedAt = this.now();
	}

	/** Whether words of the turn are still being recognized. */
	unfinal(): boolean {
		return this.live !== "" || this.talking;
	}

	/** Everything heard of the turn so far, final or not. */
	text(): string {
		return join(this.finals, this.live);
	}

	/** When the turn ends if nothing more is heard, or null when there is
	 * nothing to send or the talk button is held. */
	endsAt(): number | null {
		if (this.push()) {
			if (this.releasedAt === null) return null;
			return this.releasedAt + (this.live || this.talking ? RELEASE_MS : 0);
		}
		if (!this.finals && !this.live) return null;
		const wait = this.live ? UNFINAL_MS : goesOn(this.finals) ? GOES_ON_MS : 0;
		return this.lastAt + this.opts().pauseMs + wait;
	}

	/** The turn, once it has ended; it starts afresh. */
	poll(): Turn | null {
		const at = this.endsAt();
		if (at === null || this.now() < at) return null;
		return this.take();
	}

	/** The turn now, whatever is heard of it; null when nothing is. */
	take(): Turn | null {
		const text = this.text();
		const turn = { text, lastAt: this.lastAt };
		this.clear();
		return text ? turn : null;
	}

	clear() {
		this.last = "";
		this.finals = "";
		this.live = "";
		this.talking = false;
		this.releasedAt = null;
	}
}
