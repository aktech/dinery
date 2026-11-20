// A machine's error reply in words the app can show: what went wrong and,
// where the app knows it, what to do.

export function inPlainWords(message: string, machine: string): string {
	const m = message.trim();
	if (m === "not allowed") return `${machine} does not take this change from this device. Make it on ${machine} with the dine command.`;
	if (m === "this device was removed from the fleet") return `This device was removed from the fleet. On ${machine}, add it again with dine device add.`;
	const s = m.charAt(0).toUpperCase() + m.slice(1);
	return /[.!?]$/.test(s) ? s : `${s}.`;
}
