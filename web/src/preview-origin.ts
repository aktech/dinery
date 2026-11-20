// Where previews open. Each port opens on a separate origin that serves
// the preview service worker, so a previewed page can never read the app.

const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]"]);

/**
 * The preview origin from the app's `config.json`, or "" when there is
 * none: then previews go through the machine's LAN address instead.
 * Service workers need a secure context, so a preview origin is https or
 * a loopback http address, and never the app's own origin.
 */
export function previewOrigin(config: unknown, app: URL): string {
	const value = (config as { previewOrigin?: unknown } | null)?.previewOrigin;
	if (typeof value !== "string") return "";
	let url: URL;
	try {
		url = new URL(value);
	} catch {
		return "";
	}
	const secure = url.protocol === "https:" || (url.protocol === "http:" && LOOPBACK.has(url.hostname));
	if (!secure || url.origin === app.origin) return "";
	return url.origin;
}
