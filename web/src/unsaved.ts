/** A change the person made in a form: not the terminal's own input, nor a field marked as scratch (an address bar). */
export function isEdit(e: Event): boolean {
	const t = e.target as HTMLElement;
	return e.isTrusted && !!t.closest?.("form") && !t.closest("[data-scratch], .term-host");
}
