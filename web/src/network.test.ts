import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DEV_HOSTS, defaultNetwork, formOf, hostProblem, networkOf, reachSentence, validHost, type NetForm } from "./network.ts";

const cases = JSON.parse(readFileSync(new URL("./net-cases.json", import.meta.url), "utf8"));
const expand = (n: { allowlist: boolean; allow: string[]; deny: string[] }) => ({ ...n, allow: n.allow.flatMap((h) => (h === "@dev" ? DEV_HOSTS : [h])) });

test("the Network section sends dined what `dine new --net ...` sends for the same choice", () => {
	for (const c of cases.requests) assert.deepEqual(networkOf(c.form), expand(c.network), `dine new ${c.cli.join(" ")}`);
});

test("a network read back shows as the choice that made it, so Sandbox settings and defaults open where they were left", () => {
	for (const c of cases.requests) assert.deepEqual(formOf(networkOf(c.form)), c.form, `dine new ${c.cli.join(" ")}`);
	// A list that happens to hold the dev hosts and more is still the dev choice plus those.
	assert.deepEqual(formOf({ allowlist: true, allow: [...DEV_HOSTS.slice().reverse(), "nas.home.arpa"], deny: [] }), { preset: "dev", allow: ["nas.home.arpa"], deny: [] });
});

test("hosts the form accepts are exactly those dined accepts", () => {
	for (const c of cases.hosts) assert.equal(validHost(c.host), c.ok, JSON.stringify(c.host));
});

test("a new agent preselects the starter's default, else the owner's, never another person's", () => {
	for (const c of cases.defaults) assert.deepEqual(defaultNetwork({ networks: c.networks }, c.who), c.network, c.about);
	assert.deepEqual(defaultNetwork(null, null), { allowlist: false, allow: [], deny: [] }, "a machine that has not answered yet");
});

test("switching choice keeps what was typed but sends only what that choice uses", () => {
	const typed: NetForm = { preset: "open", allow: ["10.0.0.20"], deny: ["ads.example.com"] };
	assert.deepEqual(networkOf({ ...typed, preset: "only" }), { allowlist: true, allow: ["10.0.0.20"], deny: [] });
	assert.deepEqual(networkOf({ ...typed, preset: "none" }), { allowlist: true, allow: [], deny: [] });
});

test("adding a host says what is wrong with it, and nothing for a good one", () => {
	const form: NetForm = { preset: "only", allow: ["example.com"], deny: [] };
	assert.equal(hostProblem(" Example.COM ", form), "example.com is in the list already.");
	assert.match(hostProblem("https://example.com", form) ?? "", /without https:\/\//);
	assert.match(hostProblem("example.com:8080", form) ?? "", /without a port/);
	assert.match(hostProblem("localhost", form) ?? "", /not a host/);
	assert.equal(hostProblem("nas.home.arpa", form), null);
});

test("the sentence says what the sandbox can reach, credentials included", () => {
	assert.equal(reachSentence(networkOf({ preset: "open", allow: [], deny: [] }), []), "The public internet. Never this machine or your home network.");
	assert.equal(reachSentence(networkOf({ preset: "open", allow: ["10.0.0.20"], deny: ["ads.example.com"] }), []), "The public internet except ads.example.com, plus 10.0.0.20. Never this machine or the rest of your home network.");
	assert.equal(reachSentence(networkOf({ preset: "open", allow: ["example.com"], deny: [] }), []), "The public internet, plus example.com. Never this machine or your home network.");
	assert.equal(reachSentence(networkOf({ preset: "none", allow: [], deny: [] }), ["api.anthropic.com"]), "Nothing but api.anthropic.com, for its credentials.");
	assert.equal(reachSentence(networkOf({ preset: "none", allow: [], deny: [] }), []), "Nothing. Not even package registries or model APIs.");
	assert.equal(reachSentence(networkOf({ preset: "only", allow: ["example.com"], deny: [] }), ["example.com", "github.com"]), "Only example.com, and github.com for its credentials.");
});
