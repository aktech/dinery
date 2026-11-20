import { test } from "node:test";
import assert from "node:assert/strict";
import { answerWithin, nextStep, pairLink, pairOrigin, readPairLink, showCode } from "./pairing.ts";

const token = "a".repeat(40) + "234567zyxwvu";
const machine = "0f".repeat(32);

test("the iPhone app's link and a browser's carry the same one-time code", () => {
	assert.equal(pairLink("app", "https://dine.example.com", { token, machine }), `dinery://pair#t=${token}&m=${machine}`);
	assert.equal(pairLink("web", "https://dine.example.com", { token, machine }), `https://dine.example.com/pair#t=${token}&m=${machine}`);
});

test("a device reads the code back from the page it opens", () => {
	const url = new URL(pairLink("web", "https://dine.example.com", { token, machine }));
	assert.deepEqual(readPairLink(url.pathname, url.hash), { token, machine });
});

test("anything else is not a link to sign in with", () => {
	for (const [path, hash] of [
		["/", `#t=${token}&m=${machine}`],
		["/pair", ""],
		["/pair", `#t=${token}`],
		["/pair", `#t=${token.toUpperCase()}&m=${machine}`],
		["/pair", `#t=${token}x&m=${machine}`],
		["/pair", `#t=${token}&m=${machine.slice(1)}`],
		["/pair", `#t=${token}&m=${machine}&t=${"b".repeat(52)}`],
	])
		assert.equal(readPairLink(path, hash), null, `${path}${hash}`);
});

test("the code reads in two halves", () => {
	assert.equal(showCode("BCDFGHJK"), "BCDF-GHJK");
});

test("waiting follows the machine's answers (RFC 8628)", () => {
	assert.deepEqual(nextStep("authorization_pending", 5), { kind: "wait", interval: 5 });
	assert.deepEqual(nextStep("slow_down", 5), { kind: "wait", interval: 10 });
	assert.deepEqual(nextStep("admitted", 5), { kind: "admitted" });
	assert.deepEqual(nextStep("access_denied", 5), { kind: "refused" });
	// Gone (expired, or replaced): ask for a new code.
	assert.deepEqual(nextStep("expired_token", 5), { kind: "again" });
	assert.deepEqual(nextStep("invalid_grant", 5), { kind: "again" });
	assert.deepEqual(nextStep("something_new", 5), { kind: "again" });
});

test("a machine that never answers is given up on with a reason the screen shows", async () => {
	await assert.rejects(answerWithin(new Promise(() => {}), 20), /no answer within 0\.02 s/);
	assert.equal(await answerWithin(Promise.resolve("code"), 20), "code");
	await assert.rejects(answerWithin(Promise.reject(new Error("refused")), 20), /refused/);
});

const local = new URL("http://127.0.0.1:7433/settings/devices");

test("on this machine's own page, the QR code opens the app on its LAN address, where a phone reaches it", () => {
	assert.deepEqual(pairOrigin({ lanApp: "http://10.0.0.20:7433" }, local), { origin: "http://10.0.0.20:7433", phoneCanOpen: true });
	assert.deepEqual(pairOrigin({ lanApp: "http://100.100.1.2:7433/" }, new URL("http://localhost:7433/")), { origin: "http://100.100.1.2:7433", phoneCanOpen: true });
});

test("without the LAN app, a loopback page's link is one no phone can open, and says so", () => {
	for (const c of [null, {}, { lanApp: 42 }, { lanApp: "not a url" }, { lanApp: "https://evil.example.com" }, { lanApp: "http://203.0.113.9:7433" }, { lanApp: "javascript:alert(1)" }]) {
		assert.deepEqual(pairOrigin(c, local), { origin: "http://127.0.0.1:7433", phoneCanOpen: false }, JSON.stringify(c));
	}
});

test("a page reached from elsewhere keeps its own origin, whatever config.json says", () => {
	const hosted = new URL("https://dine.example.com/");
	assert.deepEqual(pairOrigin({ lanApp: "http://10.0.0.20:7433" }, hosted), { origin: "https://dine.example.com", phoneCanOpen: true });
	const lan = new URL("http://10.0.0.20:7433/");
	assert.deepEqual(pairOrigin({}, lan), { origin: "http://10.0.0.20:7433", phoneCanOpen: true });
});
