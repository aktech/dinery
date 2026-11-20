import { test } from "node:test";
import assert from "node:assert/strict";
import { pushAskDue, webPushBlocker } from "./push-ask.ts";

test("a page without https (a phone on the LAN app) is told notifications need https, not to add it to the Home Screen", () => {
	const why = webPushBlocker({ secure: false, pushManager: false, iphone: true });
	assert.match(why ?? "", /https/);
	assert.doesNotMatch(why ?? "", /Home Screen/);
	assert.match(webPushBlocker({ secure: false, pushManager: false, iphone: false }) ?? "", /https/);
});

test("over https, an iPhone browser tab is sent to the Home Screen, and a browser with Web Push may go ahead", () => {
	assert.match(webPushBlocker({ secure: true, pushManager: false, iphone: true }) ?? "", /Home Screen/);
	assert.equal(webPushBlocker({ secure: true, pushManager: false, iphone: false }), "This browser cannot receive notifications.");
	assert.equal(webPushBlocker({ secure: true, pushManager: true, iphone: true }), null);
});
import type { BellEntry } from "./inbox.ts";

const entry = (kind: string, read = false): BellEntry => ({ machine: "m1", read, notice: { id: `n-${kind}`, kind, title: "api", text: "", link: "/a/m1/a1", at_ms: 0 } as unknown as BellEntry["notice"] });

test("the iPhone app asks for notifications the first time an agent needs input while it is open", () => {
	assert.equal(pushAskDue([entry("needs_input")], { asked: false, on: false }), true);
});

test("it asks once: not after it has asked, and not when notifications are already on", () => {
	assert.equal(pushAskDue([entry("needs_input")], { asked: true, on: false }), false);
	assert.equal(pushAskDue([entry("needs_input")], { asked: false, on: true }), false);
});

test("nothing else asks: other notices, or a need already read", () => {
	assert.equal(pushAskDue([entry("message"), entry("finished")], { asked: false, on: false }), false);
	assert.equal(pushAskDue([entry("needs_input", true)], { asked: false, on: false }), false);
	assert.equal(pushAskDue([], { asked: false, on: false }), false);
});
