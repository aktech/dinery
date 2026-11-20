import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceName } from "./device-name.ts";

const IPHONE = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";
const IPAD = "Mozilla/5.0 (iPad; CPU OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";
const LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)";

test("the iPhone app names itself an app, not a browser", () => {
	assert.equal(deviceName(IPHONE, "ios"), "iPhone app");
	assert.equal(deviceName(IPAD, "ios"), "iPad app");
});

test("Safari on the same iPhone stays a browser", () => {
	assert.equal(deviceName(IPHONE, null), "iPhone browser");
});

test("the desktop app stays the desktop app", () => {
	assert.equal(deviceName(LINUX, "desktop"), "Linux desktop app");
	assert.equal(deviceName(LINUX, null), "Linux browser");
});
