import { mock, test } from "node:test";
import assert from "node:assert/strict";
import type { Dine, Link, MachineState } from "./dine.ts";
import { Store } from "./schedules-store.ts";

/** A Dine whose machines can change link, as the real one does when a watch connects. */
function fakeDine(link: Link, runs: { status: string }[] = []) {
	const listeners = new Set<() => void>();
	const requests: unknown[] = [];
	const state: MachineState = { machine: { id: "m1", name: "pico", relay: "" }, link, error: null, workspaces: [] };
	const dine = {
		states: new Map([["m1", state]]),
		subscribe: (l: () => void) => (listeners.add(l), () => listeners.delete(l)),
		request: async (_m: unknown, req: unknown) => {
			requests.push(req);
			return { result: "schedules", schedules: [{ id: "s1" }], runs, next: {} };
		},
	} as unknown as Dine;
	return {
		dine,
		requests,
		setLink(l: Link) {
			state.link = l;
			listeners.forEach((f) => f());
		},
	};
}

const settle = () => new Promise((r) => setTimeout(r, 0));

test("the list loads when the first machine comes online, without waiting for the refresh interval", async () => {
	const f = fakeDine("connecting");
	const store = new Store(f.dine);
	const off = store.subscribe(() => {});
	await settle();
	assert.equal(store.data.loaded, false);
	f.setLink("online");
	await settle();
	assert.equal(store.data.loaded, true);
	assert.equal(store.data.schedules.length, 1);
	off();
});

test("machines changing state after the list loaded do not refetch it", async () => {
	const f = fakeDine("online");
	const store = new Store(f.dine);
	const off = store.subscribe(() => {});
	await settle();
	f.setLink("online");
	f.setLink("online");
	await settle();
	assert.equal(f.requests.length, 1);
	off();
});

test("with every machine offline and nothing loaded, the store reports that nothing is reachable", async () => {
	const f = fakeDine("connecting");
	const store = new Store(f.dine);
	const off = store.subscribe(() => {});
	assert.equal(store.reach(), "connecting");
	f.setLink("offline");
	assert.equal(store.reach(), "none");
	f.setLink("online");
	assert.equal(store.reach(), "online");
	off();
});

/** Lets replies resolve while setTimeout is mocked. */
const flush = () => new Promise((r) => setImmediate(r));

test("while a run is going the list refreshes every few seconds, so it turns done or failed without a reload", async () => {
	mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"] });
	try {
		const runs = [{ status: "running" }];
		const f = fakeDine("online", runs);
		const off = new Store(f.dine).subscribe(() => {});
		await flush();
		assert.equal(f.requests.length, 1);
		mock.timers.tick(3_000);
		await flush();
		assert.equal(f.requests.length, 2);
		// Once it finished, back to the slow refresh: 20 s after the last.
		runs[0].status = "succeeded";
		mock.timers.tick(15_000);
		await flush();
		assert.equal(f.requests.length, 2);
		mock.timers.tick(6_000);
		await flush();
		assert.equal(f.requests.length, 3);
		off();
	} finally {
		mock.timers.reset();
	}
});
