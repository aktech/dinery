// The name a device asks to be added under (`dine device add <key> --name ...`).

/** Which native shell runs the app: the Linux desktop app, the iPhone app, or none (a browser). */
export type Shell = "desktop" | "ios" | null;

export function deviceName(ua: string, shell: Shell): string {
	const kind = /iPhone/.test(ua) ? "iPhone" : /iPad/.test(ua) ? "iPad" : /Android/.test(ua) ? "Android" : /Mac/.test(ua) ? "Mac" : /Linux/.test(ua) ? "Linux" : "browser";
	if (shell === "desktop") return `${kind} desktop app`;
	if (shell === "ios") return `${kind} app`;
	return `${kind} browser`;
}
