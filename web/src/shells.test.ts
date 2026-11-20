import { test } from "node:test";
import assert from "node:assert/strict";
import { isShell, shellRequest, shellUnavailable } from "./shells.ts";

test("a login bash command is a shell; any other command or agent is not", () => {
	assert.equal(isShell({ kind: "command", line: "bash -l" }), true);
	assert.equal(isShell({ kind: "command", line: "bash" }), false);
	assert.equal(isShell({ kind: "command", line: "bash -l -c ls" }), false);
	assert.equal(isShell({ kind: "claude" }), false);
	assert.equal(isShell({ kind: "preset", id: "pi" }), false);
});

test("opening a shell adds a login bash, with no prompt, to the sandbox", () => {
	const req = shellRequest("w1");
	assert.deepEqual(req, { op: "add_agent", workspace: "w1", agent: { harness: { kind: "command", line: "bash -l" }, prompt: null } });
	assert.equal(req.op === "add_agent" && isShell(req.agent.harness), true);
});

test("a shell can open only in a running sandbox on a machine in reach", () => {
	assert.equal(shellUnavailable("running", "online", "studio"), null);
	assert.equal(shellUnavailable("running", "offline", "studio"), "Cannot reach studio. Try again when it is back.");
	assert.equal(shellUnavailable("running", "connecting", "studio"), "Connecting to studio.");
	assert.equal(shellUnavailable("stopped", "online", "studio"), "Start the sandbox first.");
	assert.equal(shellUnavailable("creating", "online", "studio"), "The sandbox is still starting.");
	assert.equal(shellUnavailable("restarting", "online", "studio"), "The sandbox is restarting.");
	assert.equal(shellUnavailable("failed", "online", "studio"), "Start the sandbox first.");
});
