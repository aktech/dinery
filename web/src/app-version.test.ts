import { test } from "node:test";
import assert from "node:assert/strict";
import { bundleIn, verdict, versionWatch } from "./app-version.ts";

const page = (css: string) =>
	`<script src="/assets/theme-T1.js"></script><link rel="stylesheet" href="/assets/app-${css}.css"><script type="module" src="/assets/app-J1.js"></script>`;

test("a bundle is named by the hashes of the files its page loads", () => {
	assert.equal(bundleIn(page("C1")), "C1.J1.T1");
	// A build that changed only its stylesheet is another bundle.
	assert.notEqual(bundleIn(page("C2")), bundleIn(page("C1")));
	// A build without hashed names (a dev build, the demo) has no identity: nothing to compare.
	assert.equal(bundleIn('<script src="/theme.js"></script><script type="module" src="/app.js"></script>'), null);
	// Other files under assets (fonts, the wasm client) are reached through these and change their hashes.
	assert.equal(bundleIn('<link rel="preload" href="/assets/FiraSans-Regular-4EEUODOF.woff2">'), null);
});

test("a newer build is offered once its origin serves it, never loaded on its own", () => {
	// dined runs a newer build, but the page's origin still serves this one: wait.
	assert.equal(verdict("OLD", "OLD"), "stay");
	// The page could not be read: nothing to offer on a guess.
	assert.equal(verdict("OLD", null), "stay");
	// A build with no identity has nothing to compare.
	assert.equal(verdict(null, "NEW"), "stay");
	assert.equal(verdict("OLD", "NEW"), "offer");
});

/** A tab on bundle OLD at API level `api`, whose origin serves `served()`, recording every reload and full navigation. */
function tab(served: () => string | null, unsaved = () => false, api: number | null = 1) {
	const loads: string[] = [];
	const timers: { f: () => void; ms: number }[] = [];
	const w = versionWatch({
		running: "OLD",
		api: () => api,
		served: async () => served(),
		unsaved,
		reload: () => void loads.push("reload"),
		assign: (url) => void loads.push(url),
		later: (f, ms) => {
			timers.push({ f, ms });
			return () => {};
		},
	});
	return { w, loads, timers };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

test("a deploy never reloads the open page: it shows a notice the person can dismiss", async () => {
	const { w, loads } = tab(() => "NEW");
	let heard = 0;
	w.listen(() => heard++);
	w.reported("NEW");
	await settle();
	assert.deepEqual(loads, [], "the page reloaded by itself");
	assert.equal(w.ready(), true);
	assert.ok(heard > 0, "the notice was not told");
	w.dismiss();
	assert.equal(w.ready(), false, "dismissed, the notice stays away");
	// More deploys of the same build do not bring it back.
	w.reported("NEW");
	await settle();
	assert.equal(w.ready(), false);
	assert.deepEqual(loads, []);
});

test("Reload in the notice loads the new build", async () => {
	const { w, loads } = tab(() => "NEW");
	w.reported("NEW");
	await settle();
	w.take();
	assert.deepEqual(loads, ["reload"]);
});

test("the next move to another screen takes a waiting build, as a full page load of that screen", async () => {
	const { w, loads } = tab(() => "NEW");
	// Before any newer build: screens change in the page.
	assert.equal(w.navigate("/a/m1/agent-1"), false);
	w.reported("NEW");
	await settle();
	w.dismiss();
	assert.equal(w.navigate("/settings"), true);
	assert.deepEqual(loads, ["/settings"]);
});

test("a move to another screen with unsaved edits stays in the page", async () => {
	const { w, loads } = tab(() => "NEW", () => true);
	w.reported("NEW");
	await settle();
	assert.equal(w.navigate("/settings"), false);
	assert.deepEqual(loads, []);
});

test("a machine on a newer build while the origin lags: the origin is read again later, still without a reload", async () => {
	let now = "OLD";
	const { w, loads, timers } = tab(() => now);
	w.reported("NEW");
	await settle();
	assert.equal(w.ready(), false);
	now = "NEW";
	timers.shift()!.f();
	await settle();
	assert.equal(w.ready(), true);
	assert.deepEqual(loads, []);
});

test("a machine whose API this page cannot speak: the page says so, then reloads onto the new build", async () => {
	const { w, loads, timers } = tab(() => "NEW");
	w.reported("NEW", 2);
	await settle();
	assert.equal(w.forced(), true, "the page did not say it must reload");
	assert.deepEqual(loads, [], "it reloaded before saying so");
	const reload = timers.find((t) => t.ms >= 5_000);
	assert.ok(reload, "no reload after the notice");
	reload.f();
	assert.deepEqual(loads, ["reload"]);
});

test("only a higher API level forces: the same level, an unknown one, or a page that knows none only offers", async () => {
	for (const [api, own] of [[1, 1], [undefined, 1], [2, null]] as const) {
		const { w, loads, timers } = tab(() => "NEW", () => false, own);
		w.reported("NEW", api);
		await settle();
		assert.equal(w.forced(), false, `forced at ${api} on ${own}`);
		assert.equal(w.ready(), true);
		for (const t of timers) t.f();
		assert.deepEqual(loads, []);
	}
});

test("an incompatible machine while the origin still serves this page: no reload into the same page", async () => {
	let now = "OLD";
	const { w, loads, timers } = tab(() => now);
	w.reported("NEW", 2);
	await settle();
	assert.equal(w.forced(), false);
	assert.deepEqual(loads, []);
	now = "NEW";
	timers.shift()!.f();
	await settle();
	assert.equal(w.forced(), true, "the level was forgotten while the origin lagged");
});
