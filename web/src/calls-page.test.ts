// The call pages as they render: a call waiting for approval shows its number
// and goal plainly, a live one its running transcript, an ended one its outcome.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import type { Call } from "./types.ts";

const SRC = new URL(".", import.meta.url).pathname;

async function load() {
	const out = await build({
		stdin: { contents: `import { renderToString } from "preact-render-to-string";\nimport { h } from "preact";\nexport { CallPage, CallsPage } from "./calls-page";\nexport { CallsConnector } from "./calls-connector";\nexport { callStoreOf } from "./calls-store";\nexport { mergedCalls } from "./calls-view";\nexport { renderToString, h };`, resolveDir: SRC, loader: "tsx" },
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

const call = (more: Partial<Call>): Call => ({
	id: "0123456789abcdef",
	ask: { to: "+442079460123", business: "Example Bistro", on_behalf_of: "Bob", goal: "Book a table for 2 at 19:30 on Friday.", source: "https://bistro.example.com/contact" },
	state: "awaiting_approval",
	created_ms: Date.now() - 60_000,
	workspace: "ws000001",
	agent: null,
	agent_title: "Dinner plans",
	owner: null,
	...more,
});

const limits = { max_minutes: 5, per_day: 5, daily_spend_usd: 5, record: true };

function dine() {
	return { states: new Map([["m1", { link: "online", machine: { id: "m1", name: "lab" } }]]), subscribe: () => () => {}, request: async () => ({ result: "error", message: "not in a test" }) };
}

async function page(c: Call, connected = true) {
	const m = await load();
	const d = dine();
	m.callStoreOf(d).data = { list: m.mergedCalls([["m1", [c]]]), settings: new Map([["m1", { connected, numbers: ["+442079460000"], limits, editable: true }]]), error: null, loaded: true };
	return { m, d, html: m.renderToString(m.h(m.CallPage, { dine: d, id: c.id })) as string };
}

test("a call waiting for approval shows the number, the business, whom it is for, the goal and where the number came from", async () => {
	const { html } = await page(call({}));
	assert.match(html, /Approve this call\?/);
	assert.match(html, /class="call-number">\+442079460123</);
	assert.match(html, /Example Bistro/);
	assert.match(html, /calling on behalf of Bob/);
	assert.match(html, /Book a table for 2 at 19:30 on Friday\./);
	assert.match(html, /href="https:\/\/bistro.example.com\/contact"/);
	assert.match(html, /never gives payment details/);
	assert.match(html, /Hangs up after 5 min · recording on/);
});

test("a live call shows its transcript as it comes, and an ended one its outcome and recording", async () => {
	const live = await page(call({ state: "in_progress", started_ms: Date.now() - 30_000, transcript: [{ who: "assistant", text: "Hello, I'm an AI assistant calling on behalf of Bob." }, { who: "callee", text: "Example Bistro, how can I help?" }] }));
	assert.match(live.html, /In progress/);
	assert.match(live.html, /calling on behalf of Bob\./);
	assert.match(live.html, /how can I help\?/);
	assert.doesNotMatch(live.html, /Approve this call/);
	const ended = await page(call({ state: "ended", cost_milli_usd: 420, recording_url: "https://storage.vapi.example/rec.wav", outcome: { achieved: true, summary: "Booked for 2 at 19:30 on Friday.", reference: "B-42", payment_requested: true } }));
	assert.match(ended.html, /Booked for 2 at 19:30 on Friday\./);
	assert.match(ended.html, /B-42/);
	assert.match(ended.html, /none were given/);
	assert.match(ended.html, /href="https:\/\/storage.vapi.example\/rec.wav"/);
	assert.match(ended.html, /\$0\.42/);
});

test("a recording link that is not https is not made a link", async () => {
	const { html } = await page(call({ state: "ended", recording_url: "javascript:alert(1)", outcome: { achieved: false, summary: "No answer.", payment_requested: false } }));
	assert.doesNotMatch(html, /javascript:/);
});

test("the connector card asks for the private key until the machine holds one, then shows the number calls go out from", async () => {
	const m = await load();
	const d = dine();
	const s = m.callStoreOf(d);
	s.data = { list: [], settings: new Map([["m1", { connected: false, limits, editable: true }]]), error: null, loaded: true };
	const off: string = m.renderToString(m.h(m.CallsConnector, { dine: d, machine: { id: "m1", name: "lab" } }));
	assert.match(off, /Not connected/);
	s.data = { list: [], settings: new Map([["m1", { connected: true, numbers: ["+442079460000"], limits, editable: true }]]), error: null, loaded: true };
	const on: string = m.renderToString(m.h(m.CallsConnector, { dine: d, machine: { id: "m1", name: "lab" } }));
	assert.match(on, /Calls go out from \+442079460000/);
	assert.match(on, /Connected/);
});
