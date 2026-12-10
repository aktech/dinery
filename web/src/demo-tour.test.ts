// The demo tours (?demo=agents&tour=fleet|agent|start): which tour an address asks for, and how a tour waits and loops.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

const tour = await (async () => {
	const out = await build({
		stdin: { contents: `export * from "./demo-tour.ts";`, resolveDir: SRC, loader: "ts" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".css": "empty" },
		logLevel: "silent",
	});
	return import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
})();

test("an address on the demo names one of the three tours, played once unless it asks to loop", () => {
	assert.deepEqual(tour.tourAsked("?demo=agents&tour=fleet"), { name: "fleet", loop: false });
	assert.deepEqual(tour.tourAsked("?demo=agents&tour=agent&loop=1"), { name: "agent", loop: true });
	assert.deepEqual(tour.tourAsked("?tour=start&demo=agents"), { name: "start", loop: false });
	assert.equal(tour.tourAsked("?demo=agents"), null);
	assert.equal(tour.tourAsked("?demo=agents&tour=nope"), null);
	// The tours play on the demo's agents and machines: never on a real fleet, nor on another demo's data.
	assert.equal(tour.tourAsked("?tour=fleet"), null);
	assert.equal(tour.tourAsked("?demo=empty&tour=fleet"), null);
});

test("a step waits for what it needs, gives up naming it, and stops at once when the tour is stopped", async () => {
	const stop = new AbortController();
	let n = 0;
	assert.equal(await tour.until(() => (++n >= 3 ? "there" : null), stop.signal), "there");
	await assert.rejects(tour.until(function theMenu() { return null; }, stop.signal, 50), /waited in vain for .*theMenu/);
	const waiting = assert.rejects(tour.until(() => null, stop.signal), { name: "AbortError" });
	const sleeping = assert.rejects(tour.sleep(60_000, stop.signal), { name: "AbortError" });
	stop.abort();
	await waiting;
	await sleeping;
	await assert.rejects(tour.sleep(10, stop.signal), { name: "AbortError" });
});

test("in the app a tour plays once, or with loop starts over from a fresh app, also after a step that never came", async () => {
	const run = async (loop: boolean, play: () => Promise<void>) => {
		const seen: string[] = [];
		await tour.playHere({ name: "agent", loop }, {
			play: async () => (seen.push("play"), play()),
			fresh: () => seen.push("fresh"),
			rest: 0,
		});
		return seen;
	};
	assert.deepEqual(await run(false, async () => {}), ["play"]);
	assert.deepEqual(await run(true, async () => {}), ["play", "fresh"]);
	assert.deepEqual(await run(true, async () => { throw new Error("the tour waited in vain for the menu"); }), ["play", "fresh"]);
	assert.deepEqual(await run(false, async () => { throw new Error("the tour waited in vain for the menu"); }), ["play"]);
});

test("each tour opens the app straight on its own first screen, never the agent list", async () => {
	const { parseRoute } = await import("./route.ts");
	const first = (name: string) => parseRoute(tour.tourPath(name), "").view;
	assert.deepEqual(first("fleet"), { name: "hosts" });
	assert.deepEqual(first("agent"), { name: "agent", machine: "m-workstation", agent: "a1b2c3d4:0" });
	assert.equal(first("start").name, "new");
});

test("the tour finds the agent's words in the terminal however they wrap, a further line's indent and all", () => {
	// xterm's rows, one after another: a phone's narrow terminal breaks "Run it" from "against staging".
	const rows = { textContent: "● The migration is ready and the tests pass. Run it  against staging now?" };
	assert.equal(tour.says(rows, "Run it against staging"), true);
	assert.equal(tour.says(rows, "checkout totals match"), false);
	assert.equal(tour.says(null, "Run it"), false);
});
