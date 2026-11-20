import { test } from "node:test";
import assert from "node:assert/strict";
import { inPlainWords } from "./machine-error.ts";

test("a refusal says the change has to be made on the machine itself", () => {
	assert.equal(inPlainWords("not allowed", "machine-a"), "machine-a does not take this change from this device. Make it on machine-a with the dine command.");
});

test("a removed device is told how to come back", () => {
	assert.equal(inPlainWords("this device was removed from the fleet", "machine-a"), "This device was removed from the fleet. On machine-a, add it again with dine device add.");
});

test("any other message reads as a sentence", () => {
	assert.equal(inPlainWords("the folder /srv/data no longer exists", "machine-a"), "The folder /srv/data no longer exists.");
	assert.equal(inPlainWords("Disk full.", "machine-a"), "Disk full.");
});
