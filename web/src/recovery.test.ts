import { test } from "node:test";
import assert from "node:assert/strict";
import { archiveName, checkpointRows, crashed, failureLogName, readArchive } from "./recovery.ts";
import type { AgentInfo, Response } from "./types.ts";

const agent = (a: Partial<AgentInfo>): AgentInfo => ({ id: "w1:0", harness: { kind: "claude" }, prompt: null, status: { state: "idle" }, ...a });

test("an agent crashed when it exited with an error and nobody stopped it", () => {
	assert.equal(crashed(agent({ status: { state: "exited", code: 137 } })), true);
	assert.equal(crashed(agent({ status: { state: "exited", code: 0 } })), false, "a clean exit is no crash");
	assert.equal(crashed(agent({ status: { state: "exited", code: 143 }, stopped: true })), false, "stopped on purpose");
	assert.equal(crashed(agent({ status: { state: "working" } })), false);
});

test("checkpoints read as project, branch and how long ago, newest first", () => {
	const now = 1_700_000_600_000;
	const rows = checkpointRows(
		[
			{ project: "api", id: "1700000000000", at_ms: 1_700_000_000_000, branch: "main" },
			{ project: "web", id: "1700000590000", at_ms: 1_700_000_590_000 },
		],
		now,
	);
	assert.deepEqual(
		rows.map((r) => [r.project, r.label]),
		[
			["web", "just now"],
			["api", "main, 10 min ago"],
		],
	);
	assert.equal(rows[1].key, "api/1700000000000");
});

test("the download is named after the sandbox and the day, with nothing a file name cannot hold", () => {
	assert.equal(archiveName("api/../x y", new Date(Date.UTC(2026, 10, 24, 12))), "api-..-x-y-files-2026-11-24.tar.gz");
});

test("a failure log downloads under the sandbox's name and the day, as safely as its files", () => {
	assert.equal(failureLogName("api server", new Date(Date.UTC(2026, 10, 24, 12))), "api-server-failure-2026-11-24.log");
	assert.equal(failureLogName("///", new Date(Date.UTC(2026, 10, 24, 12))), "sandbox-failure-2026-11-24.log");
});

test("the archive is read piece by piece until it is whole", async () => {
	const whole = new TextEncoder().encode("0123456789");
	const asked: number[] = [];
	const ask = async (offset: number): Promise<Response> => {
		asked.push(offset);
		const piece = whole.slice(offset, offset + 4);
		return { result: "profile_blob", data: btoa(String.fromCharCode(...piece)), size: whole.length };
	};
	const got = await readArchive(ask);
	assert.deepEqual(asked, [0, 4, 8]);
	assert.equal(new TextDecoder().decode(got), "0123456789");
	await assert.rejects(readArchive(async () => ({ result: "error", message: "no workspace w1" })), /no workspace w1/);
});
