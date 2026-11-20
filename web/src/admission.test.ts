import { test } from "node:test";
import assert from "node:assert/strict";
import { configMachines, signInMachine, waitForAdmission } from "./admission.ts";

test("config.json names the first machine to be added to", () => {
	const m = { id: "a".repeat(64), name: "machine-a", relay: "https://relay.example.net./" };
	const other = { ...m, id: "b".repeat(64), name: "machine-b" };
	assert.deepEqual(signInMachine({ machines: [m, other] }), m);
	assert.deepEqual(signInMachine({ machines: [{ ...m, extra: 1 }] }), m);
	assert.equal(signInMachine({ machines: [{ id: 1 }] }), null);
	assert.equal(signInMachine({ machines: [] }), null);
	assert.equal(signInMachine(null), null);
});

test("polls until the machine admits this device", async () => {
	let calls = 0;
	const admitted = await waitForAdmission(async () => ++calls === 3, 1, new AbortController().signal);
	assert.equal(admitted, true);
	assert.equal(calls, 3);
});

test("a refused or failed try counts as not admitted yet", async () => {
	const answers = [Promise.reject(new Error("connection refused")), Promise.resolve(false), Promise.resolve(true)];
	let calls = 0;
	assert.equal(await waitForAdmission(() => answers[calls++], 1, new AbortController().signal), true);
	assert.equal(calls, 3);
});

test("waits between tries", async () => {
	const at: number[] = [];
	await waitForAdmission(async () => at.push(Date.now()) === 2, 40, new AbortController().signal);
	assert.ok(at[1] - at[0] >= 35, `${at[1] - at[0]} ms apart`);
});

test("stops when the screen goes away", async () => {
	const stop = new AbortController();
	let calls = 0;
	const done = waitForAdmission(
		async () => {
			if (++calls === 2) stop.abort();
			return false;
		},
		1,
		stop.signal,
	);
	assert.equal(await done, false);
	await new Promise((r) => setTimeout(r, 20));
	assert.equal(calls, 2);
});

test("a code to join is taken only for machines config.json names", () => {
	const m = { id: "a".repeat(64), name: "machine-a", relay: "https://relay.example.net./" };
	const other = { ...m, id: "b".repeat(64), name: "machine-b" };
	assert.deepEqual(configMachines({ machines: [m, { id: 1 }, other] }), [m, other]);
	assert.deepEqual(configMachines(null), []);
});
