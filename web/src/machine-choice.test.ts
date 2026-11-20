import { test } from "node:test";
import assert from "node:assert/strict";
import { defaultMachine, freeMemory, lastMachine, machineChoice, noMachineReason, rememberMachine, settled, type Candidate } from "./machine-choice.ts";
import type { HostUsage } from "./types.ts";

const usage = (available: number, cap: number | null = null, used = 0): HostUsage => ({
	memory: { used_mib: used, cap_mib: cap, host_total_mib: 64_000, host_available_mib: available, committed_mib: 0, limit_mib: 0 },
	cpu: { cores: 8, used_milli: null, load_centi: [0, 0, 0], committed: 0, limit: 0 },
	disk: { total_mib: 1, free_mib: 1, committed_mib: 0 },
	sandboxes: [],
});
const m = (id: string, link: Candidate["link"], u?: HostUsage | null): Candidate => ({ machine: { id, name: id.toUpperCase() }, link, usage: u });

test("free memory is what the machine has available, or what is left under dine's cap when that is less", () => {
	assert.equal(freeMemory(usage(9000)), 9000);
	assert.equal(freeMemory(usage(9000, 4000, 1000)), 3000);
	assert.equal(freeMemory(usage(2000, 4000, 1000)), 2000);
	assert.equal(freeMemory(usage(9000, 4000, 5000)), 0);
	assert.equal(freeMemory(null), null);
	assert.equal(freeMemory(undefined), null);
});

test("on a machine that says what sandboxes hold, free memory is no more than what is left for them to hold", () => {
	const full = usage(30_000);
	full.memory = { ...full.memory, limit_mib: 58_000, reserved_mib: 55_000 };
	full.sandboxes = [{ workspace: "w", state: "running", memory_mib: 1, cpu_milli: null, size: { cpus: 1, memory_mib: 4096, disk_mib: null }, reserved: { reserved_mib: 55_000, used_mib: 1, limit_mib: 58_000 } }];
	assert.equal(freeMemory(full), 3000);
	assert.equal(defaultMachine([m("full", "online", full), m("roomy", "online", usage(9000))], null), "roomy");
});

test("the default is the online machine with the most free memory, never an offline or connecting one", () => {
	assert.equal(defaultMachine([m("a", "online", usage(2000)), m("b", "online", usage(8000)), m("c", "offline")], null), "b");
	assert.equal(defaultMachine([m("a", "offline"), m("b", "connecting"), m("c", "online", usage(10))], null), "c");
	assert.equal(defaultMachine([m("a", "offline"), m("b", "connecting")], null), null);
	assert.equal(defaultMachine([], null), null);
});

test("a machine that reports no use yet comes after those that do; among equals the first listed wins", () => {
	assert.equal(defaultMachine([m("a", "online"), m("b", "online", usage(1))], null), "b");
	assert.equal(defaultMachine([m("a", "online"), m("b", "online")], null), "a");
	assert.equal(defaultMachine([m("a", "online", usage(5)), m("b", "online", usage(5))], null), "a");
});

test("the machine last picked on this browser wins while it is online", () => {
	const fleet = [m("a", "online", usage(8000)), m("b", "online", usage(10)), m("c", "offline")];
	assert.equal(defaultMachine(fleet, "b"), "b");
	assert.equal(defaultMachine(fleet, "c"), "a");
	assert.equal(defaultMachine(fleet, "gone"), "a");
});

test("a pick stands; a default once shown holds while its machine stays online, so it does not hop as memory changes", () => {
	const now = [m("a", "online", usage(10)), m("b", "online", usage(9000))];
	assert.equal(machineChoice(now, { picked: "a", held: null, last: null }), "a");
	assert.equal(machineChoice(now, { picked: null, held: "a", last: null }), "a");
	assert.equal(machineChoice([m("a", "offline"), m("b", "online", usage(1))], { picked: null, held: "a", last: null }), "b");
	assert.equal(machineChoice(now, { picked: null, held: null, last: null }), "b");
});

test("the default holds once no machine is still connecting and one online has reported its use (a machine too old never does)", () => {
	assert.equal(settled([m("a", "online", usage(1)), m("old", "online")]), true);
	assert.equal(settled([m("a", "online", usage(1)), m("b", "offline", null)]), true);
	assert.equal(settled([m("a", "online", usage(1)), m("b", "connecting")]), false);
	assert.equal(settled([m("a", "online")]), false);
	assert.equal(settled([m("a", "offline", null)]), true);
});

test("with no machine to start on, it says why", () => {
	assert.equal(noMachineReason([]), "No machine is added yet. Add one in Settings.");
	assert.equal(noMachineReason([m("a", "connecting"), m("b", "offline")]), "Connecting to A.");
	assert.equal(noMachineReason([m("a", "connecting"), m("b", "connecting")]), "Connecting to A and B.");
	assert.equal(noMachineReason([m("a", "offline")]), "A is offline.");
	assert.equal(noMachineReason([m("a", "offline"), m("b", "offline"), m("c", "offline")]), "A, B and C are offline.");
});

test("the machine picked last is remembered on this browser", () => {
	const store = new Map<string, string>();
	(globalThis as any).localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
	try {
		assert.equal(lastMachine(), null);
		rememberMachine("b");
		assert.equal(lastMachine(), "b");
	} finally {
		delete (globalThis as any).localStorage;
	}
	assert.equal(lastMachine(), null);
});
