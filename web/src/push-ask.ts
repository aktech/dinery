// Notifications are switched on in Settings > Notifications, never from a standing prompt. The iPhone app asks iOS
// for permission the native way once, at the moment it makes sense: the first time an agent needs input while the app
// is open. iOS shows its own question; Settings > Notifications asks again only when the person chooses to.

import type { BellEntry } from "./inbox.ts";

const ASKED = "dine.push.asked";

/** Whether to ask now: an unread "needs your input" is here, it has not asked before, and notifications are not on. */
export function pushAskDue(entries: BellEntry[], s: { asked: boolean; on: boolean }): boolean {
	return !s.asked && !s.on && entries.some((e) => e.notice.kind === "needs_input" && !e.read);
}

/** Why this browser cannot turn on Web Push, in plain words; null when it can. Browsers give Web Push
 * and service workers only to https and loopback pages, never to a phone on the machine's LAN address. */
export function webPushBlocker(d: { secure: boolean; pushManager: boolean; iphone: boolean }): string | null {
	if (!d.secure) return "This page was opened without https, so the browser gives it no notifications. Use the iPhone app, an https address, or email.";
	if (!d.pushManager) return d.iphone ? "Add dine to your Home Screen first: Share, then Add to Home Screen." : "This browser cannot receive notifications.";
	return null;
}

/** In the iPhone app, asks iOS once when an agent first needs input (`ask` is the app's enableNotifications). */
export function askPushOnce(inApp: boolean, entries: BellEntry[], on: boolean, ask: () => Promise<void>) {
	if (!inApp) return;
	let asked = false;
	try {
		asked = localStorage.getItem(ASKED) === "1";
	} catch {}
	if (!pushAskDue(entries, { asked, on })) return;
	try {
		localStorage.setItem(ASKED, "1");
	} catch {}
	// The machines cannot send to the app yet (docs/ios.md): enabling registers the device and says so; nothing to show.
	void ask().catch(() => {});
}
