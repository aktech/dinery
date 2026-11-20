// The agent's terminal over the whole window: the page's `term-full` class
// lays it out so (styles in terminal-view.css), and where the browser has the
// Fullscreen API it also goes really full screen. Phones without the API
// (iPhone Safari) get the layout alone.

export interface FullEnv {
	/** The page's root element, which carries the layout class. */
	root: { classList: { toggle(name: string, on: boolean): unknown } };
	/** Whether the browser is in real full screen now. */
	active(): boolean;
	/** The Fullscreen API, where the browser has it. */
	request?: () => Promise<unknown>;
	exit?: () => Promise<unknown>;
	/** Keeps Esc for the page in full screen (Chromium's Keyboard Lock): Esc then reaches the agent, and holding it leaves. */
	lock?: () => Promise<unknown>;
}

export const FULL_CLASS = "term-full";

/** `tell` hears each change of state. */
export function fullScreen(env: FullEnv, tell: (on: boolean) => void) {
	let on = false;
	/** This mode put the browser in real full screen. */
	let real = false;
	const set = (next: boolean) => {
		on = next;
		env.root.classList.toggle(FULL_CLASS, next);
		tell(next);
	};
	const enter = () => {
		if (on) return;
		set(true);
		void env.request?.().then(
			() => {
				// Left again before the browser answered.
				if (!on) return void env.exit?.().catch(() => {});
				real = true;
				void env.lock?.().catch(() => {});
			},
			() => {},
		);
	};
	const leave = () => {
		if (!on) return;
		set(false);
		if (real && env.active()) void env.exit?.().catch(() => {});
		real = false;
	};
	return {
		on: () => on,
		enter,
		leave,
		toggle: () => (on ? leave() : enter()),
		/** The browser's full screen changed (fullscreenchange): leaving it by the browser's own Esc leaves this too. */
		changed() {
			if (on && real && !env.active()) {
				real = false;
				set(false);
			}
		},
	};
}

/** The browser's own full screen, as a FullEnv. */
export function browserFull(): FullEnv {
	const el = document.documentElement;
	const kb = (navigator as Navigator & { keyboard?: { lock?: (keys: string[]) => Promise<void> } }).keyboard;
	return {
		root: el,
		active: () => document.fullscreenElement != null,
		...(typeof el.requestFullscreen === "function" && document.fullscreenEnabled !== false
			? { request: () => el.requestFullscreen({ navigationUI: "hide" }), exit: () => document.exitFullscreen() }
			: {}),
		...(typeof kb?.lock === "function" ? { lock: () => kb.lock!(["Escape"]) } : {}),
	};
}

interface KeyLike {
	type: string;
	key: string;
	ctrlKey: boolean;
	metaKey: boolean;
	altKey: boolean;
	shiftKey: boolean;
}

/** Whether a key press is the platform's full screen shortcut: Ctrl+Cmd+F on a Mac, F11 elsewhere. */
export function fullKey(e: KeyLike, mac: boolean): boolean {
	if (e.type !== "keydown" || e.altKey || e.shiftKey) return false;
	if (mac) return e.ctrlKey && e.metaKey && e.key.toLowerCase() === "f";
	return e.key === "F11" && !e.ctrlKey && !e.metaKey;
}

/** Whether Esc leaves full screen: not while the terminal has the keyboard, where Esc is the agent's. */
export function leavesFull(e: KeyLike, inTerminal: boolean): boolean {
	return e.type === "keydown" && e.key === "Escape" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && !inTerminal;
}
