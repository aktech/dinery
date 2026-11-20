// Which edge of the screen a toast shows at: the one away from the control
// the user just touched, so the message never covers what it is about; and which toasts show together.

/** `y` is the middle of the last control touched or focused, in viewport pixels. */
export function toastEdge(y: number | null, height: number): "top" | "bottom" {
	return y !== null && y > height / 2 ? "top" : "bottom";
}

/** The toasts showing once `t` joins them: one that says the same goes (a repeated message never stacks), and at most
 * three show, the oldest going first. */
export function withToast<T extends { text: string }>(showing: T[], t: T): T[] {
	return [...showing.filter((s) => s.text !== t.text).slice(-2), t];
}
