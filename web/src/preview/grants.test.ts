import { test } from "node:test";
import assert from "node:assert/strict";
import { GrantBook, type Grant } from "./grants.ts";

const grant = (workspace: string, port: number): Grant => ({ secret: "ab".repeat(32), machine: { id: "m", name: "m", relay: "r" }, workspace, port });

test("each tab keeps the grant it was opened with", () => {
	const book = new GrantBook();
	book.install(grant("aaaa1111", 8000));
	assert.equal(book.forRequest({ navigate: true, resultingClientId: "tab-a" })?.workspace, "aaaa1111");
	book.install(grant("bbbb2222", 3000));
	assert.equal(book.forRequest({ navigate: true, resultingClientId: "tab-b" })?.workspace, "bbbb2222");
	assert.equal(book.forRequest({ navigate: false, clientId: "tab-a" })?.workspace, "aaaa1111", "tab A still reaches only its own port");
	assert.equal(book.forRequest({ navigate: false, clientId: "tab-b" })?.port, 3000);
});

test("a book survives a worker restart", () => {
	const book = new GrantBook();
	book.install(grant("aaaa1111", 8000));
	book.forRequest({ navigate: true, resultingClientId: "tab-a" });
	book.install(grant("bbbb2222", 3000));
	const restored = GrantBook.from(JSON.parse(JSON.stringify(book.toJSON())));
	assert.equal(restored.forRequest({ navigate: false, clientId: "tab-a" })?.workspace, "aaaa1111");
});

test("unknown clients get nothing once several grants exist", () => {
	const book = new GrantBook();
	assert.equal(book.forRequest({ navigate: false, clientId: "x" }), null);
	book.install(grant("aaaa1111", 8000));
	book.install(grant("bbbb2222", 3000));
	assert.equal(book.forRequest({ navigate: false, clientId: "stranger" }), null);
});

test("malformed grants are refused", () => {
	const book = new GrantBook();
	for (const bad of [null, {}, { secret: 1 }, { ...grant("aaaa1111", 8000), port: 70000 }, { ...grant("../x", 8000) }]) {
		assert.throws(() => book.install(bad as Grant));
	}
});

test("trimming old grants never rebinds a tab to another grant", () => {
	const book = new GrantBook();
	book.install(grant("aaaa1111", 8000));
	book.forRequest({ navigate: true, resultingClientId: "tab-a" });
	for (let i = 0; i < 30; i++) book.install(grant("bbbb2222", 3000 + i));
	assert.equal(book.forRequest({ navigate: false, clientId: "tab-a" }), null, "the old grant is gone, not swapped");
});
