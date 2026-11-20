// /preview-auth in a fleet, through the app's real machine list (dine.ts):
// signed in over the control plane's WebSocket, the app first hears from
// that machine alone, and learns the worker holding the sandbox only once
// the fleet's list comes back. The page must not refuse in between.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

/** dine.ts and preview-auth.ts, bundled for node with the wasm client stubbed out. */
async function load() {
	const out = await build({
		stdin: { contents: `export { Dine } from "./dine"; export { findPreview } from "./preview-auth";`, resolveDir: SRC, loader: "ts" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		logLevel: "silent",
		plugins: [
			{
				name: "no-wasm",
				setup(b) {
					b.onResolve({ filter: /pkg\/dine_web\.js$/ }, () => ({ path: "wasm", namespace: "stub" }));
					b.onLoad({ filter: /.*/, namespace: "stub" }, () => ({ contents: "export default async () => {}; export class Node {}", loader: "js" }));
				},
			},
		],
	});
	return import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
}

const store = new Map<string, string>();
Object.assign(globalThis, {
	localStorage: { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) },
});
const { Dine, findPreview } = await load();

const DOMAIN = "preview.example.net";
const CP = { id: "cp", name: "cp", relay: "" };
const WORKER = { id: "worker", name: "worker", relay: "" };
const ask = { host: `8080-k3x9ab2q.${DOMAIN}`, path: "/" };

/** A watch that sends one list of sandboxes, then stays open. */
const watching = (workspaces: unknown[]) => {
	let sent = false;
	return {
		next: () => (sent ? new Promise(() => {}) : ((sent = true), Promise.resolve({ event: "workspaces", workspaces, previews: { path: "domain", domain: DOMAIN } }))),
	};
};

const settle = async () => {
	for (let i = 0; i < 50; i++) await new Promise((r) => setImmediate(r));
};

test("a sandbox on the worker is found, never refused while the fleet's list is on its way", async () => {
	const d = new Dine();
	let fleetAnswer!: () => void;
	const fleetAsked = new Promise<void>((r) => (fleetAnswer = r));
	d.transport = {
		// The control plane lists its own sandboxes; the worker the one asked for.
		watch: async (m: { id: string }) => (m.id === WORKER.id ? watching([{ id: "k3x9ab2q", ports: [8080] }]) : watching([{ id: "a1b2c3d4", ports: [3000] }])),
		request: async (_m: unknown, req: { op: string }) => {
			if (req.op !== "fleet") return { result: "error", message: "not in this test" };
			await fleetAsked;
			return { result: "fleet", machines: [CP, WORKER], clients: [], control_plane: CP.id };
		},
		reset() {},
	};
	// Over a WebSocket the gateway is known only by its address at first.
	d.states.set("", { machine: { id: "", name: "dine.example.com", relay: "" }, link: "connecting", reconnecting: false, downSince: 0, offlineSince: null, error: null, workspaces: [], synced: false });
	d.watchAll();
	await settle();
	// The control plane has listed its sandboxes; the fleet's list has not come.
	assert.equal([...d.states.values()].every((s) => s.synced), true);
	assert.equal(findPreview(ask, d).kind, "wait");
	fleetAnswer();
	await settle();
	const found = findPreview(ask, d);
	assert.equal(found.kind, "found", JSON.stringify(found));
	assert.equal(found.machine.id, WORKER.id);
	d.generation++;
});
