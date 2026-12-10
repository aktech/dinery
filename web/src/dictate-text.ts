// Where dictated words go in a text field (dictate-field.tsx): at the cursor, never over what is typed.

/** `value` with `said` put in at the cursor (after a selection, which is kept), a space either side where words
 * would otherwise touch; `cursor` is just after the words. Nothing said changes nothing. */
export function insertSaid(value: string, start: number, end: number, said: string): { value: string; cursor: number } {
	const words = said.trim();
	const at = Math.min(Math.max(start, end, 0), value.length);
	if (!words) return { value, cursor: Math.min(Math.max(start, 0), value.length) };
	const before = value.slice(0, at);
	const after = value.slice(at);
	const lead = before && !/\s$/.test(before) ? " " : "";
	const trail = after && !/^[\s.,;:!?)\]]/.test(after) ? " " : "";
	const head = before + lead + words;
	return { value: head + trail + after, cursor: head.length };
}

/** The keys that turn `shown`, typed at a prompt, into `next`: a backspace for each character after what the two
 * share, then the rest of `next`. */
export function retype(shown: string, next: string): string {
	let same = 0;
	while (same < shown.length && same < next.length && shown[same] === next[same]) same++;
	return "\x7f".repeat(shown.length - same) + next.slice(same);
}

/** The words heard so far, shown as they are recognised: `show` gets them each time they change, with what it was
 * last given. `end` shows the final words (empty: thrown away) and starts afresh for the next recording. */
export class LiveWords {
	private shown = "";
	private show: (next: string, prev: string) => void;
	constructor(show: (next: string, prev: string) => void) {
		this.show = show;
	}
	heard(words: string) {
		if (words === this.shown) return;
		const prev = this.shown;
		this.shown = words;
		this.show(words, prev);
	}
	end(words: string) {
		this.heard(words);
		this.start();
	}
	/** Starts afresh, leaving what is shown where it is. */
	start() {
		this.shown = "";
	}
}

/** Where `tail`, the end of the dictated words that may still change, is in `value`, whose dictated words end at
 * `end`; null when it is not there, or empty. */
export function tailAt(value: string, end: number, tail: string): [number, number] | null {
	const start = end - tail.length;
	if (!tail || start < 0 || value.slice(start, end) !== tail) return null;
	return [start, end];
}
