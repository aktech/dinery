import { test } from "node:test";
import assert from "node:assert/strict";
import { identityChanges } from "./identity-form.ts";

const base = { fleet: { name: "Alice Example", email: "alice@example.com" }, own: null, user: "bob@example.com", mayEditFleet: true };
const form = { name: "Alice Example", email: "alice@example.com", ownOn: false, ownName: "", ownEmail: "" };

test("an untouched form saves nothing", () => {
	assert.deepEqual(identityChanges(base, form), { changes: [], ready: false });
});

test("a new fleet name or email is one git change, for an owner only", () => {
	assert.deepEqual(identityChanges(base, { ...form, name: " Team Bot " }).changes, [{ change: "git", name: "Team Bot", email: "alice@example.com" }]);
	assert.deepEqual(identityChanges({ ...base, mayEditFleet: false }, { ...form, name: "Team Bot" }).changes, []);
	assert.equal(identityChanges(base, { ...form, email: "" }).ready, false);
});

test("switching on your own identity sets it, switching it off removes it", () => {
	assert.deepEqual(identityChanges(base, { ...form, ownOn: true, ownName: "Bob", ownEmail: "bob@example.com" }), { changes: [{ change: "set_identity", user: "bob@example.com", name: "Bob", email: "bob@example.com" }], ready: true });
	const had = { ...base, own: { name: "Bob", email: "bob@example.com" } };
	assert.deepEqual(identityChanges(had, { ...form, ownOn: false }).changes, [{ change: "remove_identity", user: "bob@example.com" }]);
	assert.deepEqual(identityChanges(had, { ...form, ownOn: true, ownName: "Bob", ownEmail: "bob@example.com" }).changes, []);
});

test("your own identity switched on but not filled in cannot be saved", () => {
	assert.equal(identityChanges(base, { ...form, ownOn: true, ownName: "Bob", ownEmail: "" }).ready, false);
});

test("someone not signed in as a person has no own identity to change", () => {
	assert.deepEqual(identityChanges({ ...base, user: null }, { ...form, ownOn: true, ownName: "Bob", ownEmail: "b@example.com" }).changes, []);
});
