/** Opens `url` in a new tab that cannot reach back into the app; false when the browser blocked it. Call it inside the
 * click, so no popup blocker stops it. `window.open` with `noopener` or `noreferrer` answers null even when the tab
 * opens, so the tab opens blank, lets go of the app, and then goes to `url`. index.html's referrer policy keeps the
 * app's address from that page. */
export function openTab(url: string, open: (url: string, target: string) => Window | null = (u, t) => window.open(u, t)): boolean {
	const tab = open("", "_blank");
	if (!tab) return false;
	tab.opener = null;
	tab.location.href = url;
	return true;
}
