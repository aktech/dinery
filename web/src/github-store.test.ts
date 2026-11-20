import { mock, test } from "node:test";
import assert from "node:assert/strict";
import type { Dine, Link, MachineState } from "./dine.ts";
import { GithubStore } from "./github-store.ts";

/** One online machine that answers every GitHub feed request with no accounts. */
function fakeDine(link: Link = "online") {
	const feeds: unknown[] = [];
	const listeners = new Set<() => void>();
	const state: MachineState = { machine: { id: "m1", name: "pico", relay: "" }, link, error: null, workspaces: [] };
	const dine = {
		states: new Map([["m1", state]]),
		subscribe: (l: () => void) => (listeners.add(l), () => listeners.delete(l)),
		request: async (_m: unknown, req: { op: string }) => {
			if (req.op === "github_feed") feeds.push(req);
			return { result: "github_feed", accounts: [] };
		},
	} as unknown as Dine;
	return {
		dine,
		feeds,
		setLink(l: Link) {
			state.link = l;
			listeners.forEach((f) => f());
		},
	};
}

/** A browser tab that can be hidden and shown, as switching tabs does. */
function fakeTab() {
	const listeners = new Set<() => void>();
	const doc = {
		visibilityState: "visible" as "visible" | "hidden",
		addEventListener: (_: string, f: () => void) => listeners.add(f),
		removeEventListener: (_: string, f: () => void) => listeners.delete(f),
	};
	(globalThis as { document?: unknown }).document = doc;
	return {
		set(v: "visible" | "hidden") {
			doc.visibilityState = v;
			listeners.forEach((f) => f());
		},
	};
}

const settle = async () => {
	for (let i = 0; i < 5; i++) await Promise.resolve();
};

test("a hidden tab left alone for ten minutes asks no machine for its GitHub feed", async (t) => {
	mock.timers.enable({ apis: ["setInterval", "Date"] });
	t.after(() => {
		mock.timers.reset();
		delete (globalThis as { document?: unknown }).document;
	});
	const tab = fakeTab();
	const f = fakeDine();
	const off = new GithubStore(f.dine).subscribe(() => {});
	await settle();
	assert.equal(f.feeds.length, 1);
	tab.set("hidden");
	for (let i = 0; i < 10; i++) {
		mock.timers.tick(60_000);
		await settle();
	}
	assert.equal(f.feeds.length, 1);
	off();
});

test("a tab shown again after more than a minute hidden asks once at once, then every minute", async (t) => {
	mock.timers.enable({ apis: ["setInterval", "Date"] });
	t.after(() => {
		mock.timers.reset();
		delete (globalThis as { document?: unknown }).document;
	});
	const tab = fakeTab();
	const f = fakeDine();
	const off = new GithubStore(f.dine).subscribe(() => {});
	await settle();
	tab.set("hidden");
	mock.timers.tick(90_000);
	await settle();
	tab.set("visible");
	await settle();
	assert.equal(f.feeds.length, 2);
	mock.timers.tick(30_000);
	await settle();
	assert.equal(f.feeds.length, 3);
	off();
});

test("a tab hidden and shown again within a minute does not ask again early", async (t) => {
	mock.timers.enable({ apis: ["setInterval", "Date"] });
	t.after(() => {
		mock.timers.reset();
		delete (globalThis as { document?: unknown }).document;
	});
	const tab = fakeTab();
	const f = fakeDine();
	const off = new GithubStore(f.dine).subscribe(() => {});
	await settle();
	tab.set("hidden");
	mock.timers.tick(20_000);
	tab.set("visible");
	await settle();
	assert.equal(f.feeds.length, 1);
	mock.timers.tick(40_000);
	await settle();
	assert.equal(f.feeds.length, 2);
	off();
});

test("an app opened in a hidden tab asks for GitHub feeds only once the tab is shown", async (t) => {
	mock.timers.enable({ apis: ["setInterval", "Date"] });
	t.after(() => {
		mock.timers.reset();
		delete (globalThis as { document?: unknown }).document;
	});
	const tab = fakeTab();
	tab.set("hidden");
	const f = fakeDine();
	const off = new GithubStore(f.dine).subscribe(() => {});
	await settle();
	assert.equal(f.feeds.length, 0);
	tab.set("visible");
	await settle();
	assert.equal(f.feeds.length, 1);
	off();
});

test("a machine that comes online while the tab is hidden is asked for its GitHub feed once the tab is shown", async (t) => {
	mock.timers.enable({ apis: ["setInterval", "Date"] });
	t.after(() => {
		mock.timers.reset();
		delete (globalThis as { document?: unknown }).document;
	});
	const tab = fakeTab();
	tab.set("hidden");
	const f = fakeDine("connecting");
	const off = new GithubStore(f.dine).subscribe(() => {});
	f.setLink("online");
	await settle();
	assert.equal(f.feeds.length, 0);
	tab.set("visible");
	await settle();
	assert.equal(f.feeds.length, 1);
	off();
});
