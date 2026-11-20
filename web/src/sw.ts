// Service worker: keeps the app shell available offline. Agent data never
// passes through here; it travels over the encrypted iroh connection.
const sw = self as unknown as ServiceWorkerGlobalScope;

const CACHE = "dine-shell-v1";

sw.addEventListener("install", () => void sw.skipWaiting());
sw.addEventListener("activate", (e) => e.waitUntil(sw.clients.claim()));

sw.addEventListener("fetch", (e) => {
	const url = new URL(e.request.url);
	if (e.request.method !== "GET" || url.origin !== sw.location.origin) return;
	// Network first so a new build shows up at once; the cache covers offline starts.
	e.respondWith(
		fetch(e.request)
			.then((r) => {
				if (r.ok) {
					const copy = r.clone();
					void caches.open(CACHE).then((c) => c.put(e.request, copy));
				}
				return r;
			})
			.catch(async () => (await caches.match(e.request)) ?? Response.error()),
	);
});

// Notifications from dined: the payload was encrypted to this browser and
// holds only a title, a line of text and where in the app it points.
sw.addEventListener("push", (e) => {
	let m: { title?: string; body?: string; machine?: string; agent?: string; link?: string } = {};
	try {
		m = e.data?.json() ?? {};
	} catch {}
	e.waitUntil(sw.registration.showNotification(m.title ?? "dine", { body: m.body ?? "", tag: m.link ?? m.agent, data: m, icon: "/brand/icon-192.png" }));
});

/** An app path from a notification, kept on this app's own origin. */
const appPath = (link: unknown): string | null => (typeof link === "string" && /^\/(?![/\\])/.test(link) ? link.slice(1) : null);

sw.addEventListener("notificationclick", (e) => {
	e.notification.close();
	const d = e.notification.data ?? {};
	const path = appPath(d.link);
	const url = new URL(path ?? `./#agent=${encodeURIComponent(d.machine ?? "")}:${encodeURIComponent(d.agent ?? "")}`, sw.registration.scope).href;
	e.waitUntil(
		sw.clients.matchAll({ type: "window" }).then(async (list) => {
			for (const c of list) {
				await c.navigate(url).catch(() => {});
				return c.focus();
			}
			return sw.clients.openWindow(url);
		}),
	);
});
