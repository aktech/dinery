import { test } from "node:test";
import assert from "node:assert/strict";
import { modelFits } from "./demo-llm.ts";

const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1";
const android = "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Mobile Safari/537.36";
const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

test("a phone loads the model only when it says it has plenty of memory; one that does not say keeps the scripted reply", () => {
	assert.equal(modelFits({ userAgent: android, deviceMemory: 8, maxTouchPoints: 5 }), true);
	assert.equal(modelFits({ userAgent: android, deviceMemory: 4, maxTouchPoints: 5 }), false);
	assert.equal(modelFits({ userAgent: iphone, maxTouchPoints: 5 }), false, "Safari does not tell, so an iPhone is not risked");
	assert.equal(modelFits({ userAgent: mac, maxTouchPoints: 5 }), false, "an iPad passes for a Mac, but has a touch screen");
});

test("a computer loads the model unless it says it has little memory", () => {
	assert.equal(modelFits({ userAgent: mac, deviceMemory: 8, maxTouchPoints: 0 }), true);
	assert.equal(modelFits({ userAgent: mac, maxTouchPoints: 0 }), true, "Firefox and Safari do not say");
	assert.equal(modelFits({ userAgent: mac, deviceMemory: 2, maxTouchPoints: 0 }), false);
});
