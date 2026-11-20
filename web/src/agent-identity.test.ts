import { test } from "node:test";
import assert from "node:assert/strict";
import { fleetIdentity, identityLine, yourAgentsIdentity } from "./agent-identity.ts";
import type { Profile } from "./types.ts";

const base: Profile = { git_name: null, git_email: null, files: {}, updated: 1, by: "m1", learn: false };
const alice: Profile = { ...base, git_name: "Alice Example", git_email: "alice@example.com" };

test("the identity reads as dine profile show prints it", () => {
	assert.equal(identityLine(alice), "Alice Example <alice@example.com>");
	assert.equal(identityLine(base), "each machine's own git identity");
	assert.equal(identityLine({ ...base, git_name: "Alice Example" }), "each machine's own git identity");
});

test("machines that agree show one identity; machines that differ say so, each with its own", () => {
	assert.deepEqual(fleetIdentity([{ machine: "machine-c", profile: alice }, { machine: "machine-b", profile: alice }]), { line: "Alice Example <alice@example.com>", differs: null });
	assert.deepEqual(fleetIdentity([{ machine: "machine-c", profile: alice }, { machine: "machine-b", profile: base }]), {
		line: "Alice Example <alice@example.com>",
		differs: [
			{ machine: "machine-c", line: "Alice Example <alice@example.com>" },
			{ machine: "machine-b", line: "each machine's own git identity" },
		],
	});
});

test("agents a person starts commit as their own identity, else the fleet's for an owner, else none", () => {
	const p: Profile = { ...alice, identities: { "carol@example.com": { name: "Carol", email: "carol@example.org" } } };
	assert.equal(yourAgentsIdentity(p, { email: "owner@example.com", role: "owner" }), null);
	assert.equal(yourAgentsIdentity(p, { email: "carol@example.com", role: "member" }), "Carol <carol@example.org>");
	assert.equal(yourAgentsIdentity(p, { email: "bob@example.com", role: "member" }), "no git identity");
	assert.equal(yourAgentsIdentity(p, { email: null, role: "owner" }), null);
});
