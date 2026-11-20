import { test } from "node:test";
import assert from "node:assert/strict";
import { encodeRequest, readResponse } from "./http.ts";

const enc = new TextEncoder();
const dec = new TextDecoder();

function reader(chunks: string[]) {
	const queue = chunks.map((c) => enc.encode(c));
	return async () => queue.shift();
}

async function text(body: ReadableStream<Uint8Array>) {
	let out = "";
	const r = body.getReader();
	for (;;) {
		const { value, done } = await r.read();
		if (done) return out;
		out += dec.decode(value, { stream: true });
	}
}

test("requests carry the method, path, body length and a fixed host", () => {
	const req = dec.decode(encodeRequest("POST", "/api?x=1", [["content-type", "text/plain"], ["host", "evil"], ["connection", "keep-alive"]], enc.encode("hi"), 8000));
	assert.equal(
		req,
		"POST /api?x=1 HTTP/1.1\r\nhost: localhost:8000\r\nconnection: close\r\naccept-encoding: identity\r\ncontent-type: text/plain\r\ncontent-length: 2\r\n\r\nhi",
	);
});

test("header values cannot smuggle a second request", () => {
	assert.throws(() => encodeRequest("GET", "/", [["x-a", "1\r\nGET /admin HTTP/1.1"]], null, 80));
	assert.throws(() => encodeRequest("GET", "/ HTTP/1.1\r\nX: y", [], null, 80));
	assert.throws(() => encodeRequest("GE T", "/", [], null, 80));
});

test("a content-length body split across chunks is read whole", async () => {
	const r = await readResponse(reader(["HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Le", "ngth: 11\r\n\r\nhello", " world"]));
	assert.equal(r.status, 200);
	assert.equal(r.statusText, "OK");
	assert.deepEqual(r.headers, [["content-type", "text/html"]]);
	assert.equal(await text(r.body), "hello world");
});

test("chunked bodies are decoded", async () => {
	const r = await readResponse(reader(["HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel", "lo\r\n6;ext=1\r\n world\r\n0\r\n\r\n"]));
	assert.equal(r.status, 201);
	assert.deepEqual(r.headers, []);
	assert.equal(await text(r.body), "hello world");
});

test("a body without length runs until the connection closes", async () => {
	const r = await readResponse(reader(["HTTP/1.0 404 Not Found\r\n\r\nno", "pe"]));
	assert.equal(r.status, 404);
	assert.equal(await text(r.body), "nope");
});

test("garbage from the sandbox is an error, not a crash", async () => {
	await assert.rejects(readResponse(reader(["NOT HTTP\r\n\r\n"])));
	await assert.rejects(readResponse(reader(["HTTP/1.1 200 OK\r\nbad header line\r\n\r\n"])));
	await assert.rejects(readResponse(reader(["HTTP/1.1 200"])), /closed/);
	await assert.rejects(readResponse(reader(["HTTP/1.1 200 OK\r\n" + "x: y\r\n".repeat(20000)])), /too large/);
});
