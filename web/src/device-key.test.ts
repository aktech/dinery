import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceKeyStore, type NativeKeychain } from "./device-key.ts";

const SECRET = "dine.secret";

function storage(init: Record<string, string> = {}) {
	const m = new Map(Object.entries(init));
	return {
		getItem: (k: string) => m.get(k) ?? null,
		setItem: (k: string, v: string) => void m.set(k, v),
		removeItem: (k: string) => void m.delete(k),
		has: (k: string) => m.has(k),
	};
}

function keychain(init: string | null = null): NativeKeychain & { value: string | null } {
	const k = {
		value: init,
		get: async () => k.value,
		set: async (s: string) => void (k.value = s),
		remove: async () => void (k.value = null),
	};
	return k;
}

test("a browser keeps the key in web storage", async () => {
	const web = storage();
	const store = deviceKeyStore(null, web);
	assert.equal(await store.get(), null);
	await store.set("s1");
	assert.equal(web.getItem(SECRET), "s1");
	assert.equal(await store.get(), "s1");
	await store.remove();
	assert.equal(web.has(SECRET), false);
});

test("the iPhone app keeps the key in the Keychain, never in web storage", async () => {
	const web = storage();
	const kc = keychain();
	const store = deviceKeyStore(kc, web);
	await store.set("s1");
	assert.equal(kc.value, "s1");
	assert.equal(web.has(SECRET), false);
	assert.equal(await store.get(), "s1");
	await store.remove();
	assert.equal(kc.value, null);
});

test("a key left in web storage moves to the Keychain", async () => {
	const web = storage({ [SECRET]: "old" });
	const kc = keychain();
	assert.equal(await deviceKeyStore(kc, web).get(), "old");
	assert.equal(kc.value, "old");
	assert.equal(web.has(SECRET), false);
});

test("the Keychain's key wins over a stale one in web storage, which is dropped", async () => {
	const web = storage({ [SECRET]: "stale" });
	const kc = keychain("kept");
	assert.equal(await deviceKeyStore(kc, web).get(), "kept");
	assert.equal(web.has(SECRET), false);
});

test("a Keychain that refuses to save keeps the key out of web storage too", async () => {
	const web = storage();
	const kc = { ...keychain(), set: async () => Promise.reject(new Error("Keychain error -25308")) };
	await assert.rejects(deviceKeyStore(kc, web).set("s1"), /Keychain error/);
	assert.equal(web.has(SECRET), false);
});
