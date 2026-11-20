// The code a terminal shows when it asks to send work here (/device):
// eight letters and digits, read the way a person types them.

/** The code as XXXX-XXXX, from any case, with or without the dash and spaces; null when it cannot be one. */
export function userCode(typed: string): string | null {
	const s = typed.replace(/[\s-]/g, "").toUpperCase();
	return /^[A-Z0-9]{8}$/.test(s) ? `${s.slice(0, 4)}-${s.slice(4)}` : null;
}

/** A span of seconds in its largest whole unit: "42 s", "4 min", "1 h". */
export function ago(secs: number): string {
	if (secs < 60) return `${Math.max(0, Math.floor(secs))} s`;
	if (secs < 3600) return `${Math.floor(secs / 60)} min`;
	return `${Math.floor(secs / 3600)} h`;
}
