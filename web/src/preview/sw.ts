// Service worker for the preview origin. Every request on this origin,
// except dine's own files under /__dine, goes to one port in one sandbox
// through a tunnel opened with a preview key that can reach nothing else.
// Each tab is bound to the grant it was opened with.

import init, { Node } from "../../pkg/dine_web.js";
import { encodeRequest, readResponse } from "./http";
import { GrantBook, type Grant } from "./grants";

const sw = self as unknown as ServiceWorkerGlobalScope;

let book: GrantBook | null = null;
let wasm: Promise<void> | null = null;
const nodes = new Map<string, Node>();

const DB = "dine-preview";

function db(): Promise<IDBDatabase> {
	return new Promise((resolve, reject) => {
		const r = indexedDB.open(DB, 2);
		r.onupgradeneeded = () => {
			if (!r.result.objectStoreNames.contains("book")) r.result.createObjectStore("book");
		};
		r.onsuccess = () => resolve(r.result);
		r.onerror = () => reject(r.error);
	});
}

async function save(b: GrantBook) {
	const d = await db();
	await new Promise((res, rej) => {
		const tx = d.transaction("book", "readwrite");
		tx.objectStore("book").put(JSON.stringify(b), "book");
		tx.oncomplete = res;
		tx.onerror = () => rej(tx.error);
	});
}

/** The worker can be stopped at any time; restore the grants on wake. */
async function loadBook(): Promise<GrantBook> {
	if (book) return book;
	const d = await db();
	const raw: string | undefined = await new Promise((res) => {
		const r = d.transaction("book").objectStore("book").get("book");
		r.onsuccess = () => res(r.result);
		r.onerror = () => res(undefined);
	});
	try {
		book = raw ? GrantBook.from(JSON.parse(raw)) : new GrantBook();
	} catch {
		book = new GrantBook();
	}
	return book;
}

async function nodeFor(g: Grant): Promise<Node> {
	wasm ??= init({ module_or_path: __DINE_WASM__ }).then(() => {});
	await wasm;
	let n = nodes.get(g.secret);
	if (!n) {
		n = new Node(g.secret);
		nodes.set(g.secret, n);
	}
	return n;
}

sw.addEventListener("install", () => void sw.skipWaiting());
sw.addEventListener("activate", (e) => e.waitUntil(sw.clients.claim()));

sw.addEventListener("message", (e) => {
	// Only dine's own opener page may install a grant.
	const from = e.source && "url" in e.source ? new URL(e.source.url) : null;
	if (!from || from.origin !== sw.location.origin || from.pathname !== "/__dine/open.html") return;
	e.waitUntil(
		loadBook().then(async (b) => {
			b.install(e.data as Grant);
			await save(b);
			e.ports[0]?.postMessage("ok");
		}),
	);
});

sw.addEventListener("fetch", (e) => {
	const url = new URL(e.request.url);
	if (url.origin !== sw.location.origin || url.pathname.startsWith("/__dine")) return;
	e.respondWith(
		proxy(e, url).catch((err) => new Response(`dine preview: ${err instanceof Error ? err.message : err}`, { status: 502, headers: { "content-type": "text/plain" } })),
	);
});

async function proxy(e: FetchEvent, url: URL): Promise<Response> {
	const b = await loadBook();
	const navigate = e.request.mode === "navigate";
	const g = b.forRequest({ navigate, clientId: e.clientId, resultingClientId: e.resultingClientId });
	if (navigate) await save(b);
	if (!g) throw new Error("this tab has no preview grant; open the port again from the dine app");
	const req = e.request;
	const body = ["GET", "HEAD"].includes(req.method) ? null : new Uint8Array(await req.arrayBuffer());
	const headers: [string, string][] = [];
	req.headers.forEach((v, k) => headers.push([k, v]));
	const bytes = encodeRequest(req.method, url.pathname + url.search, headers, body, g.port);
	const n = await nodeFor(g);
	let t;
	try {
		t = await n.tunnel(JSON.stringify(g.machine), g.workspace, g.port, true);
	} catch {
		// The relay connection may have died while the worker slept; retry once.
		n.reset();
		t = await n.tunnel(JSON.stringify(g.machine), g.workspace, g.port, true);
	}
	await t.write(bytes);
	await t.finish();
	const r = await readResponse(async () => (await t.read()) ?? undefined);
	const noBody = req.method === "HEAD" || [101, 204, 205, 304].includes(r.status);
	return new Response(noBody ? null : r.body, { status: r.status, statusText: r.statusText, headers: r.headers });
}
