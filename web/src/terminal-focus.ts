// When the agent screen puts the keyboard in its terminal: on open, on
// switching agents, when the window comes back and after a re-attach, so
// typing and dictation land in the agent. Never while the person is in a
// field or an open dialog, menu or the command bar.

/** The focused element, as much of it as the decision reads. */
export interface FocusedLike {
	tagName: string;
	isContentEditable: boolean;
	closest(selector: string): unknown;
}

/** The terminal's box: xterm's own textarea sits in it. */
const TERMINAL = ".term-host";
/** Open things that hold the keyboard while they are up. */
const OVERLAY = '[role="dialog"], [role="menu"], [role="listbox"], [popover], dialog, .palette-wrap';

/** Whether the terminal may take the keyboard from `active` (document.activeElement). */
export function mayTakeFocus(active: FocusedLike | null): boolean {
	if (!active) return true;
	if (active.closest(TERMINAL)) return true;
	if (active.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(active.tagName)) return false;
	return !active.closest(OVERLAY);
}

interface KeyLike {
	key: string;
	ctrlKey: boolean;
	metaKey: boolean;
	shiftKey: boolean;
	altKey: boolean;
}

/** Whether a key press is the jump back into the terminal: a plain I, pressed outside it and outside any field. */
export function isJumpKey(e: KeyLike, target: FocusedLike | null): boolean {
	if (e.key !== "i" || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return false;
	return !target?.closest(TERMINAL) && mayTakeFocus(target);
}
