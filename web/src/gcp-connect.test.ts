// The Google Cloud card as it renders: everything made and every role said
// before Google opens, a connection's steps and, on failure, what stays in
// the project; an account's row with what disconnecting leaves.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import type { ConnectorClient, CredInfo } from "./types.ts";

const SRC = new URL(".", import.meta.url).pathname;
(globalThis as { location?: unknown }).location = { origin: "https://dine.example.com" };

async function load() {
	const out = await build({
		stdin: { contents: `import { renderToString } from "preact-render-to-string";\nimport { h } from "preact";\nexport { GcpAccountRow, GcpSection, PlanPanel, Progress } from "./gcp-connect";\nexport { renderToString, h };`, resolveDir: SRC, loader: "tsx" },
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

const machine = { id: "m1", name: "lab" };
const dine = { states: new Map(), subscribe: () => () => {}, request: async () => ({ result: "error", message: "not in a test" }) };
const client: ConnectorClient = { id: "personal", label: "Personal", client_id: "client-1.apps.example", redirect_uri: "https://dine.example.com/connectors/callback", accounts: [] };
const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;|&#39;/g, "'").replace(/&amp;/g, "&").replace(/\s+/g, " ");

test("before Google opens, the plan lists the presets, the pool, the service account, the roles and the one-time consent", async () => {
	const m = await load();
	const t = text(m.renderToString(m.h(m.PlanPanel, { dine, machine, clients: [client], owner: true, onStarted: () => {}, onCancel: () => {} })));
	assert.match(t, /Project id/);
	assert.match(t, /Read-only Recommended/);
	assert.match(t, /Deploy to Cloud Run/);
	assert.match(t, /My own roles/);
	assert.match(t, /trusts only dine's own key: no Google key is made or kept/);
	assert.match(t, /service account only dine may act as/);
	assert.match(t, /roles\/viewer/);
	assert.match(t, /cloud-platform/);
	assert.match(t, /revokes it at once/);
	assert.match(t, /Continue to Google/);
});

test("with no Google client, Connect says to add one first", async () => {
	const m = await load();
	const html = m.renderToString(m.h(m.PlanPanel, { dine, machine, clients: [], owner: true, onStarted: () => {}, onCancel: () => {} }));
	assert.match(text(html), /through your Google OAuth client: add one first/);
});

test("a failed connection shows its steps, why, and the commands that remove what was made", async () => {
	const m = await load();
	const t = text(
		m.renderToString(
			m.h(m.Progress, {
				state: "failed",
				message: "granting the roles: Google answered PERMISSION_DENIED: denied",
				steps: ["Made workload identity pool dine-a1b2c3", "Made service account dine-a1b2c3@demo-project.iam.gserviceaccount.com", "Revoked the one-time Google token"],
				cleanup: ["gcloud iam workload-identity-pools delete dine-a1b2c3 --location=global --project=demo-project"],
				onClose: () => {},
			}),
		),
	);
	assert.match(t, /did not connect/);
	assert.match(t, /Made workload identity pool dine-a1b2c3/);
	assert.match(t, /Revoked the one-time Google token/);
	assert.match(t, /PERMISSION_DENIED/);
	assert.match(t, /stays in the project/);
	assert.match(t, /gcloud iam workload-identity-pools delete dine-a1b2c3/);
});

test("an account's row says it holds no key and its roles, and disconnecting says what stays", async () => {
	const m = await load();
	const c = {
		name: "gcp-demo-project",
		id: "gcp-demo-project",
		tags: ["work"],
		cloud: {
			provider: "gcp",
			project_id: "demo-project",
			client_email: "dine-a1b2c3@demo-project.iam.gserviceaccount.com",
			scopes: [],
			federation: { project_number: "123456789012", pool: "dine-a1b2c3", provider: "dine", issuer: "https://dine.invalid/gcp/a1b2c3", subject: "dine:a1b2c3", roles: ["roles/viewer"] },
		},
	} as unknown as CredInfo;
	const t = text(m.renderToString(m.h(m.GcpAccountRow, { dine, machine, c, reload: async () => {} })));
	assert.match(t, /No key · roles\/viewer · project demo-project/);
	assert.match(t, /Disconnect/);
	const html = m.renderToString(m.h(m.GcpAccountRow, { dine, machine, c, reload: async () => {} }));
	assert.match(html, /title="Deletes dine&#x27;s key, so dine can no longer reach the project; what dine made stays there"|title="Deletes dine's key, so dine can no longer reach the project; what dine made stays there"/);
});

test("the card says it is not connected, and how it connects", async () => {
	const m = await load();
	const t = text(m.renderToString(m.h(m.GcpSection, { dine, machine, owner: true, clients: [client], accounts: [], reload: async () => {} })));
	assert.match(t, /Google Cloud/);
	assert.match(t, /Not connected/);
	assert.match(t, /One consent; no key at Google, the roles you pick only/);
});
