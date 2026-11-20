import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { connectRequest, expiry, permissionGroups, tokenTemplate, zoneLine } from "./cloudflare-view.ts";
import type { TokenProvider } from "./types.ts";

// The same catalogue dined serves: crates/dine-proto/src/connectors.json.
const catalogue = JSON.parse(readFileSync(new URL("../../crates/dine-proto/src/connectors.json", import.meta.url), "utf8"));
const cloudflare: TokenProvider = catalogue.token_providers.find((p: TokenProvider) => p.id === "cloudflare");

const DAY = 86400;
// 26 Nov 2026, 12:00 UTC.
const now = Date.UTC(2026, 10, 26, 12) / 1000;

test("a token's end date: none, a date far off, days left within a week, then expired", () => {
	assert.equal(expiry(undefined, now), null);
	assert.deepEqual(expiry(Date.UTC(2026, 11, 12, 12) / 1000, now, "UTC"), { tone: "neutral", text: "Expires 12 Dec 2026" });
	assert.deepEqual(expiry(now + 8 * DAY, now, "UTC"), { tone: "neutral", text: "Expires 4 Dec 2026" });
	assert.deepEqual(expiry(now + 7 * DAY, now), { tone: "soon", text: "Expires in 7 days" });
	assert.deepEqual(expiry(now + 5 * DAY - 60, now), { tone: "soon", text: "Expires in 5 days" });
	assert.deepEqual(expiry(now + 1.5 * DAY, now), { tone: "soon", text: "Expires in 2 days" });
	assert.deepEqual(expiry(now + DAY, now), { tone: "soon", text: "Expires in 1 day" });
	assert.deepEqual(expiry(now + 3600, now), { tone: "soon", text: "Expires in less than a day" });
	assert.deepEqual(expiry(now, now), { tone: "expired", text: "Expired" });
	assert.deepEqual(expiry(now - DAY, now), { tone: "expired", text: "Expired" });
});

const zone = (name: string) => ({ id: `z-${name}`, name, account: "a-1" });

test("the zones a token reaches read as their names, a long list as a count", () => {
	assert.equal(zoneLine(undefined), null);
	assert.equal(zoneLine([]), null);
	assert.equal(zoneLine([zone("example.com")]), "example.com");
	assert.equal(zoneLine(["example.com", "example.org", "example.net"].map(zone)), "example.com, example.org, example.net");
	assert.equal(zoneLine(["a.example.com", "b.example.com", "c.example.com", "d.example.com"].map(zone)), "4 zones");
});

test("the token to make lists Account permissions, then Zone, the needed ones before the optional", () => {
	const groups = permissionGroups(cloudflare.permissions ?? []);
	const line = (p: { name: string; access: string; optional?: boolean }) => `${p.name} ${p.access}${p.optional ? " (optional)" : ""}`;
	assert.deepEqual(
		groups.map((g) => [g.group, g.items.map(line)]),
		[
			["Account", ["Workers Scripts Edit", "Account Settings Read", "Workers KV Storage Edit (optional)", "Workers R2 Storage Edit (optional)", "D1 Edit (optional)"]],
			["Zone", ["DNS Edit", "Zone Read", "Workers Routes Edit"]],
		],
	);
	// An optional permission listed first still goes after the needed ones.
	const mixed = permissionGroups([
		{ group: "Zone", name: "Cache Purge", access: "Purge", optional: true, why: "" },
		{ group: "Account", name: "Workers Scripts", access: "Edit", why: "" },
		{ group: "Zone", name: "DNS", access: "Edit", why: "" },
	]);
	assert.deepEqual(mixed.map((g) => [g.group, g.items.map(line)]), [
		["Account", ["Workers Scripts Edit"]],
		["Zone", ["DNS Edit", "Cache Purge Purge (optional)"]],
	]);
});

test("a pasted token connects with the token scope, its label and tags only when given", () => {
	assert.deepEqual(connectRequest(cloudflare, { token: "  cf-placeholder\n", label: "  ", tags: "" }), { op: "token_connect", provider: "cloudflare", scope: "token", token: "cf-placeholder" });
	assert.deepEqual(connectRequest(cloudflare, { token: "cf-placeholder", label: " Deploys ", tags: "Work, dns work" }), { op: "token_connect", provider: "cloudflare", scope: "token", token: "cf-placeholder", label: "Deploys", tags: ["work", "dns"] });
});

test("Cloudflare's token page opens with the needed permissions and a name filled in, never the optional ones", () => {
	const url = new URL(tokenTemplate(cloudflare)!);
	assert.equal(url.origin + url.pathname, "https://dash.cloudflare.com/profile/api-tokens");
	assert.equal(url.searchParams.get("name"), "dine agents");
	assert.equal(url.searchParams.get("accountId"), "*");
	assert.equal(url.searchParams.get("zoneId"), "all");
	const keys = JSON.parse(url.searchParams.get("permissionGroupKeys")!);
	const needed = cloudflare.permissions!.filter((x) => !x.optional);
	assert.equal(keys.length, needed.length);
	for (const k of keys) assert.match(k.type, /^(read|edit)$/);
	assert.ok(keys.some((k: { key: string; type: string }) => k.key === "workers_scripts" && k.type === "edit"));
	assert.ok(!keys.some((k: { key: string }) => k.key === "d1"), "optional permissions are left to the owner");
});

test("a service whose permissions have no template keys keeps its plain token page", () => {
	const p = { ...cloudflare, permissions: cloudflare.permissions!.map(({ key: _k, ...x }) => x) };
	assert.equal(tokenTemplate(p), null);
});
