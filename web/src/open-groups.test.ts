import { test } from "node:test";
import assert from "node:assert/strict";
import { openGroups, rememberGroup } from "./open-groups.ts";

/** A browser's storage, in memory. */
function memory() {
	const m = new Map<string, string>();
	return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), keys: () => [...m.keys()] };
}

test("every group starts closed", () => {
	assert.deepEqual([...openGroups(memory(), "credentials")], []);
});

test("a group opened stays open when the page is read again, and closing it forgets it", () => {
	const store = memory();
	rememberGroup(store, "credentials", "claude", true);
	rememberGroup(store, "credentials", "github", true);
	assert.deepEqual([...openGroups(store, "credentials")].sort(), ["claude", "github"]);
	rememberGroup(store, "credentials", "claude", false);
	assert.deepEqual([...openGroups(store, "credentials")], ["github"]);
});

test("each page remembers its own open groups", () => {
	const store = memory();
	rememberGroup(store, "credentials", "github", true);
	assert.deepEqual([...openGroups(store, "connectors")], []);
	rememberGroup(store, "connectors", "slack", true);
	assert.deepEqual([...openGroups(store, "credentials")], ["github"]);
	assert.deepEqual([...openGroups(store, "connectors")], ["slack"]);
});

test("storage that throws or holds something else leaves every group closed, without an error", () => {
	const broken = {
		getItem: (): string | null => {
			throw new Error("blocked");
		},
		setItem: () => {
			throw new Error("blocked");
		},
	};
	assert.doesNotThrow(() => rememberGroup(broken, "credentials", "claude", true));
	assert.deepEqual([...openGroups(broken, "credentials")], []);
	const store = memory();
	rememberGroup(store, "credentials", "claude", true);
	const [key] = store.keys();
	for (const junk of ["{not json", JSON.stringify({ claude: true }), JSON.stringify([1, "claude"])]) {
		store.setItem(key, junk);
		assert.deepEqual([...openGroups(store, "credentials")], [], junk);
	}
});
