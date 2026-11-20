// The Azure card as it renders: setting the fleet's app once, the choice after
// signing in with everything given said in full, and an account's row with
// what disconnecting removes and what stays in Azure.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import type { AzureAppInfo, CredInfo } from "./types.ts";

const SRC = new URL(".", import.meta.url).pathname;
(globalThis as { location?: unknown }).location = { origin: "https://dine.example.com" };

async function load() {
	const out = await build({
		stdin: { contents: `import { renderToString } from "preact-render-to-string";\nimport { h } from "preact";\nexport { AppSetup, AzureAccountRow, ChoosePanel, SetupCode } from "./azure-connect";\nexport { renderToString, h };`, resolveDir: SRC, loader: "tsx" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		plugins: [{ name: "no-wasm", setup: (b) => b.onResolve({ filter: /pkg\/dine_web\.js$/ }, () => ({ path: "wasm", namespace: "stub" })) && b.onLoad({ filter: /.*/, namespace: "stub" }, () => ({ contents: "export default () => {}; export const Client = class {};", loader: "js" })) }],
		logLevel: "silent",
	});
	return import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
}

const SUB = "5b000000-0000-4000-8000-000000000004";
const CLIENT = "0c000000-0000-4000-8000-000000000002";
const machine = { id: "m1", name: "lab" };
const dine = { states: new Map(), subscribe: () => () => {}, request: async () => ({ result: "error", message: "not in a test" }) };
const app: AzureAppInfo = { id: "a1", label: "Fleet", client_id: CLIENT, redirect_uri: "https://dine.example.com/connectors/callback", cert_pem: "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n", thumbprint: "ABCDEF0123456789ABCDEF0123456789ABCDEF01", expires: 2_100_000_000, accounts: [] };
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;|&#39;/g, "'").replace(/\s+/g, " ");

test("with no app yet, one button sets Azure up, naming the one Graph permission before any sign-in", async () => {
	const m = await load();
	const t = text(m.renderToString(m.h(m.AppSetup, { dine, machine, apps: [], owner: true, onSet: () => {} })));
	assert.match(t, /Set up Azure \(once\)/);
	assert.match(t, /AppRegistration\.Create/);
	assert.match(t, /create app registrations as you/);
	assert.match(t, /no client secret/);
	// The command line stays, out of the way.
	assert.match(t, /Advanced/);
	assert.match(t, /scripts\/azure-app\.sh https:\/\/dine\.example\.com\/connectors\/callback/);
});

test("while setting up, the code to enter and the one button that copies it and opens Microsoft", async () => {
	const m = await load();
	const t = text(m.renderToString(m.h(m.SetupCode, { start: { id: "s1", user_code: "ABCD1234", verification_uri: "https://login.microsoft.com/device", expires: 2_100_000_000, scope: "https://graph.microsoft.com/AppRegistration.Create" }, onCancel: () => {} })));
	assert.match(t, /ABCD1234/);
	assert.match(t, /Copy the code and open Microsoft/);
	assert.match(t, /AppRegistration\.Create/);
});

test("once set, the app shows its certificate and the command that adds it", async () => {
	const m = await load();
	const t = text(m.renderToString(m.h(m.AppSetup, { dine, machine, apps: [app], owner: true, onSet: () => {} })));
	assert.match(t, /certificate ABCDEF01/);
	assert.match(t, new RegExp(`az ad app credential reset --id ${CLIENT} --cert @dine-azure.pem --append`));
	assert.match(t, /Copy the certificate/);
});

test("after signing in, the choice lists the scopes and roles and says in full what will be given", async () => {
	const m = await load();
	const c = {
		id: "f1",
		tenant: "0e000000-0000-4000-8000-000000000001",
		account: "alice@example.com",
		subscriptions: [{ id: SUB, name: "Work", groups: ["agents", "prod"] }],
		roles: [
			{ key: "reader", name: "Reader", detail: "See every resource; change nothing.", resources: ["arm"] },
			{ key: "contributor", name: "Contributor", detail: "Make and change resources.", resources: ["arm"] },
		],
	};
	const t = text(m.renderToString(m.h(m.ChoosePanel, { dine, machine, app, c, onDone: () => {}, onCancel: () => {} })));
	assert.match(t, /Signed in as alice@example\.com/);
	assert.match(t, /Work \(5b000000/);
	assert.match(t, /Resource group agents/);
	assert.match(t, /Reader Recommended/);
	assert.match(t, /Another role/);
	assert.match(t, /Owner, User Access Administrator\) are refused/);
	// The one subscription is picked, the whole of it until a group is: said so before agreeing.
	assert.match(t, new RegExp(`gives its app Fleet \\(application ${CLIENT}\\) the role Reader on the whole subscription Work`));
	assert.match(t, /Give the role and connect/);
});

test("an account's row says its role and scope, and disconnecting says what stays in Azure", async () => {
	const m = await load();
	const c: CredInfo = {
		name: "azure-5b000000-agents",
		label: "Work",
		tags: ["work"],
		cloud: {
			provider: "azure",
			tenant_id: "0e000000-0000-4000-8000-000000000001",
			client_id: CLIENT,
			subscription_id: SUB,
			resources: ["https://management.azure.com"],
			connect: { app: "a1", principal_id: "05000000-0000-4000-8000-000000000003", assignments: [{ id: `/subscriptions/${SUB}/resourceGroups/agents/providers/Microsoft.Authorization/roleAssignments/r1`, scope: `/subscriptions/${SUB}/resourceGroups/agents`, role: "Reader" }], expires: 0 },
		},
	} as CredInfo;
	const t = text(m.renderToString(m.h(m.AzureAccountRow, { dine, machine, c, reload: async () => {} })));
	assert.match(t, /Reader on resource group agents in subscription 5b000000/);
	assert.match(t, /Disconnect/);
	assert.match(t, /Forget here only/);
});
