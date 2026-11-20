import { test } from "node:test";
import assert from "node:assert/strict";
import { updateLines } from "./machine-update.ts";
import type { UpdateStatus } from "./types";

const base: UpdateStatus = {
	settings: { enabled: true, channel: "edge", interval_secs: 600, paused: false, repo: "o/r", api: "https://api.github.com" },
	running: { commit: "1111111111aaaa", serial: 10, version: "0.1.3" },
	exe: "/home/u/.local/lib/dine-1111/dine",
	history: [],
	fleet: [],
};
const now = 10_000;

test("the row says what the machine runs and what it follows", () => {
	assert.deepEqual(updateLines(base, now), ["Updates on, edge channel: runs 1111111111"]);
	assert.deepEqual(updateLines({ ...base, settings: { ...base.settings, enabled: false } }, now), ["Updates off: runs 1111111111"]);
	assert.deepEqual(updateLines({ ...base, settings: { ...base.settings, paused: true } }, now), ["Updates paused, edge channel: runs 1111111111"]);
	assert.deepEqual(updateLines({ ...base, running: { commit: "", serial: 0, version: "0.1.3" } }, now), ["Updates on, edge channel: runs a local build"]);
});

test("an update in progress, a put-back one and a check error are said in plain words", () => {
	const claim = { build: { commit: "2222222222bbbb", serial: 11, version: "0.1.3" }, since: now - 30, until: now + 900 };
	assert.equal(updateLines({ ...base, claim }, now)[1], "Updating to 2222222222 (30 s)");
	const failed = { at: now - 120, build: claim.build, ok: false, detail: "dined did not come up; put back dine-1111" };
	assert.equal(updateLines({ ...base, history: [failed] }, now)[1], "2 min ago: 2222222222 failed and was put back: dined did not come up; put back dine-1111");
	const ok = { ...failed, ok: true, detail: "installed" };
	assert.equal(updateLines({ ...base, history: [ok] }, now)[1], "2 min ago: installed 2222222222");
	assert.equal(updateLines({ ...base, checked_at: now, error: "GitHub refused the token" }, now)[1], "Last check failed: GitHub refused the token");
	assert.equal(updateLines({ ...base, waiting: "waiting: b is updating to 2222222222" }, now)[1], "Now waiting: b is updating to 2222222222");
	assert.equal(updateLines({ ...base, blocked: "not installed by install.sh" }, now)[1], "Cannot update itself: not installed by install.sh");
});
