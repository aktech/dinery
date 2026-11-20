import { test } from "node:test";
import assert from "node:assert/strict";
import { chipAvatar } from "./repos.ts";
import { DEMO_REPOS } from "./demo.ts";
import { showDemoOwners } from "./demo-orgs.ts";

// The demo's repositories belong to acme (its agents' sandboxes), example-org (DEMO_REPOS and the GitHub
// credential's list) and alice (the signed-in person's own).
const owners = ["acme", ...new Set(DEMO_REPOS.map((u) => u.split("/")[3])), "alice"];

test("every owner in the demo shows a picture made for the demo, never one fetched from GitHub", () => {
	showDemoOwners();
	for (const o of owners) {
		const src = chipAvatar(`https://github.com/${o}/repo`, [], 32) ?? "";
		assert.match(src, /^data:image\//, `${o}: ${src.slice(0, 60)}`);
	}
});

test("each demo org has a logo of its own: a self-contained SVG on its own colour", () => {
	showDemoOwners();
	const orgs = owners.filter((o) => o !== "alice");
	const logos = orgs.map((o) => decodeURIComponent((chipAvatar(`https://github.com/${o}/repo`, [], 32) ?? "").replace(/^data:image\/svg\+xml,/, "")));
	assert.equal(new Set(logos).size, orgs.length, "no two orgs share a logo");
	for (const [i, svg] of logos.entries()) {
		assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 \d+ \d+">[\s\S]*<\/svg>$/, orgs[i]);
		assert.doesNotMatch(svg, /<text|href=|https?:\/\/(?!www\.w3\.org\/2000\/svg)/, `${orgs[i]}: no letters and nothing loaded from elsewhere`);
	}
	const grounds = logos.map((svg) => /<rect[^>]*fill="(#[0-9A-Fa-f]{6})"/.exec(svg)?.[1]);
	assert.ok(grounds.every(Boolean), "each is a tile in a brand colour");
	assert.equal(new Set(grounds).size, orgs.length, "and the colours differ");
});
