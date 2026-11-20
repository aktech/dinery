// The keys a phone keyboard lacks, in a row under the agent's terminal, and
// Ctrl from that row: pressed, it holds for the next key typed on the keyboard.

/** Keys a phone keyboard lacks, for a touch screen wider than a phone. */
// [shown, spoken name, bytes]
export const KEYS: [string, string, string][] = [
	["esc", "Escape", "\x1b"],
	["tab", "Tab", "\t"],
	["^C", "Control C", "\x03"],
	["↑", "Up", "\x1b[A"],
	["↓", "Down", "\x1b[B"],
	["←", "Left", "\x1b[D"],
	["→", "Right", "\x1b[C"],
	["⏎", "Enter", "\r"],
];

/** A phone's key row: Ctrl (null) holds for the next key typed; ^C is Ctrl then C. */
export const PHONE_KEYS: [string, string, string | null][] = [
	["esc", "Escape", "\x1b"],
	["tab", "Tab", "\t"],
	["ctrl", "Control", null],
	["↑", "Up", "\x1b[A"],
	["↓", "Down", "\x1b[B"],
	["←", "Left", "\x1b[D"],
	["→", "Right", "\x1b[C"],
	["⏎", "Enter", "\r"],
];

/** What `data` (the next input after Ctrl) sends: its first key as a control character when it has one. */
export function withCtrl(data: string): string {
	const c = data.charAt(0);
	if (!c) return data;
	const rest = data.slice(1);
	if (c === "?") return "\x7f" + rest;
	if (c === " ") return "\x00" + rest;
	const code = c.toUpperCase().charCodeAt(0);
	// @ A..Z [ \ ] ^ _ map onto 0x00..0x1f.
	return code >= 0x40 && code <= 0x5f ? String.fromCharCode(code - 0x40) + rest : data;
}

/** The most the visible height falls short of the window with no keyboard: Safari's bars moving, a zoom. */
const NO_KEYBOARD_PX = 120;

/** Whether a phone's keyboard is up, from the visual viewport's height and the window's. */
export const keyboardUp = (visible: number, window: number) => window - visible > NO_KEYBOARD_PX;
