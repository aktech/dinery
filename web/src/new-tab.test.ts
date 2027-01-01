import { test } from "node:test";
import assert from "node:assert/strict";
import { openTab } from "./new-tab.ts";

/** A browser's `window.open`: blocked, or a tab whose opener and address are noted in the order they are set. */
function browser(blocked = false) {
	const did: string[] = [];
	const tab = {
		set opener(o: unknown) {
			did.push(`opener ${o}`);
		},
		location: {
			set href(u: string) {
				did.push(`go ${u}`);
			},
		},
	};
	const open = (url: string, target: string, features?: string) => {
		did.push(`open "${url}" ${target}`);
		// As browsers do: with noopener the answer is null even when the tab opens.
		return blocked || /noopener|noreferrer/.test(features ?? "") ? null : (tab as unknown as Window);
	};
	return { did, open };
}

test("a tab that opens says so, and cannot reach back into the app before its page loads", () => {
	const b = browser();
	assert.equal(openTab("https://example.com/a", b.open), true);
	assert.deepEqual(b.did, ['open "" _blank', "opener null", "go https://example.com/a"]);
});

test("a blocked tab says so", () => {
	const b = browser(true);
	assert.equal(openTab("https://example.com/a", b.open), false);
	assert.deepEqual(b.did, ['open "" _blank']);
});
