import { test } from "node:test";
import assert from "node:assert/strict";
import { accessOff, isBare, startGrants } from "./bare.ts";
import { groupCreds, startAccess } from "./cred-groups.ts";

test("a sandbox, workflow or schedule target is bare when it carries a bare grant, even an empty one", () => {
	assert.equal(isBare({ bare: {} }), true);
	assert.equal(isBare({ bare: { notify: true } }), true);
});

test("without a bare grant, or from an older machine that sends null, it has the full profile", () => {
	assert.equal(isBare({}), false);
	assert.equal(isBare({ bare: null }), false);
	assert.equal(isBare(undefined), false);
});

const open = { allowlist: false, allow: [], deny: [] };
const none = { allowlist: true, allow: [], deny: [] };
const dev = { allowlist: true, allow: ["github.com"], deny: [] };

test("a full start sends what the form holds and no bare grant", () => {
	assert.deepEqual(startGrants({ profile: "full", notify: true, credentials: ["github"], network: open, networkPicked: false, delegate: 2 }), { credentials: ["github"], network: open, delegate: 2 });
});

test("a bare start reaches nothing unless a network was picked here, and never starts other agents", () => {
	assert.deepEqual(startGrants({ profile: "bare", notify: false, credentials: [], network: open, networkPicked: false, delegate: 2 }), { credentials: [], network: none, delegate: 0, bare: {} });
	assert.deepEqual(startGrants({ profile: "bare", notify: false, credentials: ["github"], network: dev, networkPicked: true, delegate: 0 }), { credentials: ["github"], network: dev, delegate: 0, bare: {} });
});

test("a bare start may send notifications only when that is turned on", () => {
	assert.deepEqual(startGrants({ profile: "bare", notify: true, credentials: [], network: open, networkPicked: false, delegate: 0 }).bare, { notify: true });
});

const gh = { name: "github", env: "GH_TOKEN", hosts: ["github.com"] };
const claude = { name: "claude", env: "CLAUDE_CODE_OAUTH_TOKEN", hosts: ["api.anthropic.com"] };
const given = (rows: Record<string, { on: boolean }>) => Object.entries(rows).filter(([, r]) => r.on).map(([env]) => env).sort();

test("a bare start is given no credential by default, only the agent's own sign-in and what was switched on here", () => {
	const groups = groupCreds([gh, claude]);
	const full = startAccess(groups, { required: claude.env, off: accessOff("full", [gh, claude], new Set()) });
	assert.deepEqual(given(full), [claude.env, gh.env].sort());
	const bare = startAccess(groups, { required: claude.env, off: accessOff("bare", [gh, claude], new Set()) });
	assert.deepEqual(given(bare), [claude.env]);
	const chosen = startAccess(groups, { required: claude.env, off: accessOff("bare", [gh, claude], new Set()), edits: { [gh.env]: { on: true } } });
	assert.deepEqual(given(chosen), [claude.env, gh.env].sort());
});
