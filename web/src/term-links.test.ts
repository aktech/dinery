import { test } from "node:test";
import assert from "node:assert/strict";
import { findLinks, linkAt, linkTarget, parseOsc8 } from "./term-links.ts";

const urls = (text: string) => findLinks(text).map((l) => l.url);

test("finds http and https addresses in a line of output", () => {
	assert.deepEqual(urls("Opened https://github.com/example/app/pull/12 and http://example.com/a?b=1#c ok"), ["https://github.com/example/app/pull/12", "http://example.com/a?b=1#c"]);
});

test("leaves sentence punctuation and closing quotes or brackets outside the address", () => {
	assert.deepEqual(urls("See https://example.com/docs."), ["https://example.com/docs"]);
	assert.deepEqual(urls("(see https://example.com/a)"), ["https://example.com/a"]);
	assert.deepEqual(urls('"https://example.com/a",'), ["https://example.com/a"]);
	assert.deepEqual(urls("<https://example.com/a>"), ["https://example.com/a"]);
	assert.deepEqual(urls("[link](https://example.com/a)"), ["https://example.com/a"]);
});

test("keeps brackets that belong to the address", () => {
	assert.deepEqual(urls("https://en.example.org/wiki/Foo_(bar) next"), ["https://en.example.org/wiki/Foo_(bar)"]);
});

test("a local dev server's address is a link", () => {
	assert.deepEqual(urls("  ➜  Local:   http://localhost:5173/"), ["http://localhost:5173/"]);
});

test("nothing else is a link: other schemes, bare words, a scheme with no host", () => {
	assert.deepEqual(urls("javascript:alert(1) file:///etc/passwd example.com https:// done"), []);
});

test("where each link starts and ends in the text", () => {
	assert.deepEqual(findLinks("go https://a.example/x now"), [{ url: "https://a.example/x", start: 3, end: 22 }]);
});

test("the link under a column, if any", () => {
	const text = "go https://a.example/x now";
	assert.equal(linkAt(text, 3)?.url, "https://a.example/x");
	assert.equal(linkAt(text, 21)?.url, "https://a.example/x");
	assert.equal(linkAt(text, 22), null);
	assert.equal(linkAt(text, 0), null);
});

test("a local address opens as the sandbox's preview of that port", () => {
	assert.deepEqual(linkTarget("http://localhost:5173/"), { kind: "preview", port: 5173 });
	assert.deepEqual(linkTarget("http://127.0.0.1:8000/api"), { kind: "preview", port: 8000 });
	assert.deepEqual(linkTarget("http://0.0.0.0:3000"), { kind: "preview", port: 3000 });
	assert.deepEqual(linkTarget("http://[::1]:4000/"), { kind: "preview", port: 4000 });
	assert.deepEqual(linkTarget("http://localhost/"), { kind: "preview", port: 80 });
	assert.deepEqual(linkTarget("https://localhost/"), { kind: "preview", port: 443 });
});

test("any other http(s) address opens in the browser", () => {
	assert.deepEqual(linkTarget("https://github.com/example/app/pull/12"), { kind: "web", url: "https://github.com/example/app/pull/12" });
});

test("other schemes open nothing", () => {
	for (const u of ["javascript:alert(1)", "file:///etc/passwd", "data:text/html,x", "not a url", "ssh://example.com"]) assert.equal(linkTarget(u), null, u);
});

test("an OSC 8 sequence opens a link with its address, or closes it with none", () => {
	assert.equal(parseOsc8("id=a1;https://example.com/x"), "https://example.com/x");
	assert.equal(parseOsc8(";https://example.com/a;b"), "https://example.com/a;b");
	assert.equal(parseOsc8(";"), null);
	assert.equal(parseOsc8(""), null);
});
