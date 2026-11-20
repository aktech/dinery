// New agent's Access list as it renders: several accounts of one kind, each its own switch.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import type { CredInfo } from "./types.ts";

const SRC = new URL(".", import.meta.url).pathname;

async function load() {
	const out = await build({
		stdin: { contents: `import { renderToString } from "preact-render-to-string";\nimport { h } from "preact";\nexport { AccessPicker } from "./agent-fields";\nexport { groupCreds, startAccess, pickedCreds } from "./cred-groups";\nexport { renderToString, h };`, resolveDir: SRC, loader: "tsx" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		// The machine's wasm client is not built for tests, and rendering never calls it.
		plugins: [{ name: "no-wasm", setup: (b) => b.onResolve({ filter: /pkg\/dine_web\.js$/ }, () => ({ path: "wasm", namespace: "stub" })) && b.onLoad({ filter: /.*/, namespace: "stub" }, () => ({ contents: "export default () => {}; export const Client = class {};", loader: "js" })) }],
		logLevel: "silent",
	});
	return import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
}

const aws = (name: string, account: string, tags?: string[]): CredInfo => ({ name, env: "AWS_ACCESS_KEY_ID", hosts: [], tags, cloud: { provider: "aws", access_key_id: "AKIAEXAMPLEEXAMPLE", role_arn: `arn:aws:iam::${account}:role/agents`, services: [], regions: [] } });

test("two AWS accounts given at once: each its own switch, saying which account it is, the first marked as used when none is named", async () => {
	const m = await load();
	const creds = [aws("aws-a", "111111111111", ["work"]), aws("aws-b", "222222222222"), { name: "github", env: "GH_TOKEN", hosts: ["api.github.com"] }, { name: "acme-dev", env: "AWS_ACCESS_KEY_ID", hosts: [], cloud: { provider: "aws" as const, access_key_id: "AKIAIOSFODNN7EXAMPLE", services: [], regions: [] } }];
	const rows = m.startAccess(m.groupCreds(creds), { keep: new Set(["aws-a", "aws-b"]) });
	const access = { creds, rows, set: () => {}, picked: m.pickedCreds(creds, rows), reload: async () => {} };
	const html: string = m.renderToString(m.h(m.AccessPicker, { dine: {}, m: undefined, access }));
	assert.match(html, /AWS account 111111111111/);
	assert.match(html, /AWS account 222222222222/);
	assert.equal(html.match(/aria-label="Give the agent AWS aws-[ab]"[^>]*checked/g)?.length, 2, html);
	assert.equal(html.match(/First: used when none is named/g)?.length, 1);
	assert.ok(html.indexOf("First: used when none is named") < html.indexOf("AWS account 111111111111"), "on the first account's row");
	assert.match(html, /tag-pill[^>]*>work</);
	assert.doesNotMatch(html, /AWS aws-[ab] account for the agent/, "no account picker on a row that is one account");
	assert.match(html, /AWS acme-dev/, "an account with only a key is called by its name");
	assert.doesNotMatch(html, /(AKIA|ASIA)[A-Z0-9]{16}/, "never a full access key id");
});
