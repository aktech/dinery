import { test } from "node:test";
import assert from "node:assert/strict";
import { accessGroups } from "./boot-access-view.ts";
import type { CredInfo } from "./types.ts";

const NOW = 1_800_000_000;
const gh = (name: string, login: string, tags?: string[]): CredInfo => ({ name, env: "GH_TOKEN", hosts: ["github.com"], tags, identity: { kind: "github", status: "ok", checked: NOW, login, ending: "1234" } });
const claude: CredInfo = { name: "alice-max", env: "CLAUDE_CODE_OAUTH_TOKEN", hosts: ["api.anthropic.com"], identity: { kind: "claude", status: "ok", checked: NOW, ending: "Q2aa" } };
const aws: CredInfo = { name: "acme-dev", env: "AWS_ACCESS_KEY_ID", hosts: [], tags: ["work"], cloud: { provider: "aws", access_key_id: "AKIAEXAMPLE", services: [], regions: [] } };

test("the credentials an agent gets read as one row each, under their provider, Claude first", () => {
	const g = accessGroups([aws, gh("gh-work", "bob", ["work"]), claude, gh("gh-home", "alice")]);
	assert.deepEqual(
		g.map((x) => [x.label, x.rows.map((r) => r.name)]),
		[
			["Claude", ["alice-max"]],
			["GitHub", ["gh-home", "gh-work"]],
			["AWS", ["acme-dev"]],
		],
	);
	assert.deepEqual(g[1].rows[1].tags, ["work"]);
});

test("a token is called by the name its owner gave it, never by its last characters", () => {
	const [only] = accessGroups([claude]);
	assert.equal(only.rows[0].name, "alice-max");
	assert.ok(!only.rows[0].name.includes("Q2aa"));
});

test("a credential that is not there any more keeps its reference, in a group of its own, last", () => {
	const g = accessGroups(["old-token", claude]);
	assert.deepEqual(
		g.map((x) => [x.label, x.rows.map((r) => r.name)]),
		[
			["Claude", ["alice-max"]],
			["Not found", ["old-token"]],
		],
	);
	assert.equal(g[1].rows[0].cred, null);
});
