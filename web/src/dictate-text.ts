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
