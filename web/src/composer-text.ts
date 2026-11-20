// What the phone's message box sends from its draft.

/** The draft as a message: trimmed at its ends, its own lines kept; null when there is nothing to send. */
export function messageOf(draft: string): string | null {
	const text = draft.trim();
	return text ? text : null;
}
