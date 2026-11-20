import { test } from "node:test";
import assert from "node:assert/strict";
import { blockedSites, browserIssues, browserSummary, lastUse, pickProfile, profileFiles, savedLine, sitesLine, tar } from "./chrome-profiles-view.ts";
import type { ProfileUse } from "./types.ts";

test("a profile's sites a network blocks: off an allow list, or on the open internet's deny list", () => {
	const sites = ["github.com", "mail.example.com", "docs.example.com"];
	assert.deepEqual(blockedSites(sites, { allowlist: true, allow: ["github.com", "*.example.com"], deny: [] }), []);
	assert.deepEqual(blockedSites(sites, { allowlist: true, allow: ["github.com"], deny: [] }), ["mail.example.com", "docs.example.com"]);
	// A wildcard reaches names under it, not the bare name.
	assert.deepEqual(blockedSites(["example.com"], { allowlist: true, allow: ["*.example.com"], deny: [] }), ["example.com"]);
	assert.deepEqual(blockedSites(sites, { allowlist: false, allow: [], deny: ["mail.example.com"] }), ["mail.example.com"]);
	assert.deepEqual(blockedSites(sites, { allowlist: false, allow: [], deny: [] }), []);
});

test("from a chosen folder only one profile's cookies and local storage are taken", () => {
	// The user-data folder: its Default profile.
	const picked = profileFiles(["Chrome/Default/Cookies", "Chrome/Default/History", "Chrome/Default/Local Storage/leveldb/000003.log", "Chrome/Default/Local Storage/leveldb/LOCK", "Chrome/Profile 1/Cookies", "Chrome/Local State"]);
	assert.deepEqual(picked, {
		files: [
			["Chrome/Default/Cookies", "Default/Cookies"],
			["Chrome/Default/Local Storage/leveldb/000003.log", "Default/Local Storage/leveldb/000003.log"],
		],
	});
	// One profile's own folder, whatever it is called.
	assert.deepEqual(profileFiles(["Profile 2/Cookies", "Profile 2/Local Storage/leveldb/1.ldb"]), {
		files: [
			["Profile 2/Cookies", "Default/Cookies"],
			["Profile 2/Local Storage/leveldb/1.ldb", "Default/Local Storage/leveldb/1.ldb"],
		],
	});
	assert.match((profileFiles(["Chrome/Default/History"]) as { error: string }).error, /Cookies/);
	// Several profiles and no Default: which one is not ours to guess.
	assert.match((profileFiles(["Chrome/Profile 1/Cookies", "Chrome/Profile 2/Cookies"]) as { error: string }).error, /one profile/);
});

test("the archive is a ustar dined reads: one header and padded body per file, then two empty blocks", () => {
	const t = tar([{ path: "Default/Cookies", data: new Uint8Array([1, 2, 3]) }]);
	assert.equal(t.length, 512 + 512 + 1024);
	const head = t.subarray(0, 512);
	const text = (a: number, b: number) => new TextDecoder().decode(head.subarray(a, b)).replace(/\0.*$/, "");
	assert.equal(text(0, 100), "Default/Cookies");
	assert.equal(parseInt(text(124, 136), 8), 3);
	assert.equal(text(257, 262), "ustar");
	assert.equal(String.fromCharCode(head[156]), "0");
	// The checksum is the sum of the header with its own field as spaces.
	const sum = [...head].reduce((s, b, i) => s + (i >= 148 && i < 156 ? 32 : b), 0);
	assert.equal(parseInt(text(148, 156), 8), sum);
	assert.deepEqual([...t.subarray(512, 515)], [1, 2, 3]);
});

test("a profile's sites read short, and its last use names the agent", () => {
	assert.equal(sitesLine([]), "Not signed in anywhere yet");
	assert.equal(sitesLine(["github.com"]), "github.com");
	assert.equal(sitesLine(["a.example.com", "b.example.com", "c.example.com", "d.example.com"]), "a.example.com, b.example.com, c.example.com and 1 more");
	const use = (profile: string, started_ms: number, agent: string): ProfileUse => ({ profile, workspace: "w1", machine: "m1", agent, started_ms, saved: false });
	assert.equal(lastUse([use("p1", 2, "Sign-in"), use("p2", 1, "x")], "p2")?.agent, "x");
	assert.equal(lastUse([], "p1"), undefined);
});

test("what saving says: where it is signed in, that nothing was signed in, or what is locked", () => {
	const p = { id: "p", name: "Work", read_only: false, sites: ["github.com"], cookies: 3, locked_cookies: 0, size: 1, created_ms: 0, updated_ms: 0 };
	assert.equal(savedLine(p), "Work saved, signed in to github.com");
	assert.equal(savedLine({ ...p, sites: [], cookies: 0 }), "Work saved, but it holds no sign-in yet: sign in to a site, then Update it");
	assert.equal(savedLine({ ...p, locked_cookies: 2 }), "Work saved, signed in to github.com. 2 of 3 cookies are locked to the computer they came from");
});

test("an agent's Chrome profiles: the first picked is first, and the summary names them all", () => {
	let chosen = pickProfile([], "Work", true);
	chosen = pickProfile(chosen, "Personal", true);
	assert.deepEqual(chosen, ["Work", "Personal"]);
	assert.deepEqual(pickProfile(chosen, "Work", true), ["Work", "Personal"], "picked once");
	assert.deepEqual(pickProfile(chosen, "Work", false), ["Personal"]);
	assert.equal(browserSummary([]), "No Chrome profile");
	assert.equal(browserSummary(["Work"]), "Signed in as Work");
	assert.equal(browserSummary(["Work", "Personal"]), "Signed in as Work and Personal");
	assert.equal(browserSummary(["Work", "Personal", "Shop"]), "Signed in as Work, Personal and Shop");
});

test("what is wrong with an agent's Chrome profiles: one that is gone, and each one's blocked sites", () => {
	const p = (name: string, sites: string[]) => ({ id: name, name, read_only: false, sites, cookies: 1, locked_cookies: 0, size: 1, created_ms: 0, updated_ms: 0 });
	const mine = [p("Work", ["github.com"]), p("Personal", ["mail.example.com"])];
	const net = { allowlist: true, allow: ["github.com"], deny: [] };
	assert.deepEqual(browserIssues(["Work", "Personal", "Old"], mine, net), {
		missing: ["Old"],
		blocked: [{ name: "Personal", sites: ["mail.example.com"] }],
	});
	assert.deepEqual(browserIssues(["Work"], mine, null), { missing: [], blocked: [] });
	// Before the list arrives nothing is missing.
	assert.deepEqual(browserIssues(["Old"], null, net), { missing: [], blocked: [] });
});
