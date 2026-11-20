// The app's watch loops when the sign-in session in front of dined is gone.
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

/** dine.ts and ws-transport.ts, bundled for node with the wasm client stubbed out. */
async function load() {
	const out = await build({
		stdin: { contents: `export { Dine } from "./dine"; export { SignedOutError } from "./ws-transport";`, resolveDir: SRC, loader: "ts" },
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

const { Dine, SignedOutError } = await load();

/** A Dine with one machine whose every watch fails with `fail()`. */
function setup(fail: () => Error) {
	const d = new Dine();
	let watches = 0;
	d.transport = {
		watch: async () => {
			watches++;
			throw fail();
		},
		reset() {},
	};
	const machine = { id: "m1", name: "pico", relay: "" };
	d.states.set("m1", { machine, link: "connecting", reconnecting: false, downSince: 0, offlineSince: null, error: null, workspaces: [], synced: false });
	let emits = 0;
	d.subscribe(() => emits++);
	return { d, watches: () => watches, emits: () => emits };
}

/** Lets every pending promise settle, then moves the clock on. */
async function after(ms: number) {
	for (let i = 0; i < 20; i++) await Promise.resolve();
	mock.timers.tick(ms);
	for (let i = 0; i < 20; i++) await Promise.resolve();
}

test("a watch refused because the session is gone stops every watch and marks the app signed out", async (t) => {
	mock.timers.enable({ apis: ["setTimeout", "Date"] });
	t.after(() => mock.timers.reset());
	const { d, watches, emits } = setup(() => new SignedOutError());
	assert.equal(d.sessionGone, false);
	d.watchAll();
	await after(0);
	assert.equal(d.sessionGone, true);
	assert.ok(emits() > 0);
	await after(60_000);
	assert.equal(watches(), 1);
	// Coming back to the foreground or online does not start again.
	d.reconnect();
	await after(60_000);
	assert.equal(watches(), 1);
});

test("a watch that fails for another reason is retried with backoff, still signed in", async (t) => {
	mock.timers.enable({ apis: ["setTimeout", "Date"] });
	t.after(() => mock.timers.reset());
	const { d, watches } = setup(() => new Error("cannot reach dine"));
	d.watchAll();
	await after(0);
	assert.equal(watches(), 2, "the first retry is at once");
	await after(200);
	assert.equal(watches(), 2);
	await after(150);
	assert.equal(watches(), 3);
	assert.equal(d.sessionGone, false);
	d.generation++;
});
