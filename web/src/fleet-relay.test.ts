import { test } from "node:test";
import assert from "node:assert/strict";
import { dialed, fleetRelayFrom } from "./fleet-relay.ts";

const m = { id: "a".repeat(64), name: "machine-a", relay: "https://euc1-1.relay.n0.iroh.link/" };
const own = "https://relay.example.com/";

test("once the fleet has its own relay, every machine is dialed through it", () => {
	assert.deepEqual(dialed(m, own), { ...m, relay: own });
	assert.equal(m.relay, "https://euc1-1.relay.n0.iroh.link/", "the machine itself is left as it was");
});

test("without a fleet relay a machine is dialed where it announced itself", () => {
	assert.deepEqual(dialed(m, null), m);
});

test("config.json's relay wins over the one this browser saved", () => {
	assert.equal(fleetRelayFrom({ relay: own }, "https://old.example.com/"), own);
	assert.equal(fleetRelayFrom({ machines: [] }, own), own);
	assert.equal(fleetRelayFrom(null, null), null);
});

test("a relay that is not an https URL is ignored", () => {
	for (const bad of ["http://relay.example.com/", "relay.example.com", 7, ""]) {
		assert.equal(fleetRelayFrom({ relay: bad }, null), null, String(bad));
		assert.equal(fleetRelayFrom(null, bad as string), null, String(bad));
	}
});
