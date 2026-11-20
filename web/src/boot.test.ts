import { test } from "node:test";
import assert from "node:assert/strict";
import { bootProgress, bootSteps, failureSentence } from "./boot.ts";

const shown = (s: ReturnType<typeof bootSteps>) => s.map((x) => `${x.phase} ${x.label}`);

test("the checklist follows the sandbox's detail, and the base image step shows only while it builds", () => {
	assert.deepEqual(shown(bootSteps("booting the sandbox", "creating")), ["done Create the sandbox", "now Boot the sandbox", "todo Prepare the code", "todo Start the agent"]);
	assert.deepEqual(shown(bootSteps("building the base image (first run only)", "creating")).slice(0, 2), ["done Create the sandbox", "now Build the base image, first run only"]);
	assert.deepEqual(shown(bootSteps("preparing api-server", "creating"))[2], "now Prepare api-server");
});

test("an install dined reports shows as its own step before the agent starts", () => {
	assert.deepEqual(shown(bootSteps("Installing Pi 1.5.2", "creating")), ["done Create the sandbox", "done Boot the sandbox", "done Prepare the code", "now Install Pi 1.5.2", "todo Start the agent"]);
});

test("an agent known to install on first start shows the step from the beginning, and it is done only once the install was seen", () => {
	const pi = { name: "Pi", seen: false };
	assert.deepEqual(shown(bootSteps("creating the sandbox", "creating", pi)), ["now Create the sandbox", "todo Boot the sandbox", "todo Prepare the code", "todo Install Pi", "todo Start the agent"]);
	assert.deepEqual(shown(bootSteps("starting the agent", "creating", pi)).slice(3), ["now Install Pi", "todo Start the agent"]);
	assert.deepEqual(shown(bootSteps("starting the agent", "creating", { ...pi, seen: true })).slice(3), ["done Install Pi", "now Start the agent"]);
});

test("the stop fills in as the steps pass, and is full once the sandbox runs", () => {
	assert.equal(bootProgress("creating the sandbox", "creating"), 0.5 / 4);
	assert.equal(bootProgress("Installing Pi 1.5.2", "creating", { name: "Pi", seen: false }), 3.5 / 5);
	assert.equal(bootProgress(null, "running"), 1);
});

test("a failure reads as one sentence: capitalized, with one full stop", () => {
	assert.equal(failureSentence("git clone failed: repository not found"), "Git clone failed: repository not found.");
	assert.equal(failureSentence("the snapshot is missing; the sandbox was left untouched."), "The snapshot is missing; the sandbox was left untouched.");
	assert.equal(failureSentence("msb start failed: no space left on device\n"), "Msb start failed: no space left on device.");
	assert.equal(failureSentence(null), "It stopped while starting.");
});
