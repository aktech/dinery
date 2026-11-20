import { test } from "node:test";
import assert from "node:assert/strict";
import { clientSteps, splitConnections } from "./client-steps.ts";
import type { CredInfo } from "./types";

test("Cloudflare's client is made in Cloudflare, with the scopes of its presets", () => {
	const s = clientSteps("cloudflare", ["account:read", "zone:read"]);
	assert.match(s.before.join(" "), /Manage Account > OAuth clients/);
	assert.match(s.redirect, /redirect URL/);
	assert.match(s.after.join(" "), /client_secret_post/);
	assert.match(s.after.join(" "), /user:read/);
	assert.match(s.after.join(" "), /zone:read/);
	assert.doesNotMatch([...s.before, ...s.after].join(" "), /Google/);
	assert.match(clientSteps("google", []).before.join(" "), /Google Cloud console/);
});

test("a provider's card lists its OAuth accounts apart from its API tokens", () => {
	const oauth = { name: "cloudflare-a", env: "CLOUDFLARE_API_TOKEN", hosts: [], oauth: { scopes: [] }, connection: { provider: "cloudflare" } } as unknown as CredInfo;
	const token = { name: "cloudflare-deploys", env: "CLOUDFLARE_API_TOKEN", hosts: [], connection: { provider: "cloudflare" } } as unknown as CredInfo;
	assert.deepEqual(splitConnections([token, oauth]), { accounts: [oauth], tokens: [token] });
});
