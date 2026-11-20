import { test } from "node:test";
import assert from "node:assert/strict";
import { encodeFrame, FrameReader, handshakeRequest, readHandshake } from "./ws.ts";

const enc = new TextEncoder();
const dec = new TextDecoder();

test("client frames are masked and carry the right length", () => {
	const mask = new Uint8Array([1, 2, 3, 4]);
	const f = encodeFrame(1, enc.encode("hi"), mask);
	assert.deepEqual([...f.slice(0, 6)], [0x81, 0x82, 1, 2, 3, 4]);
	assert.deepEqual([...f.slice(6)], [0x68 ^ 1, 0x69 ^ 2]);
	const big = encodeFrame(1, new Uint8Array(300), mask);
	assert.deepEqual([...big.slice(0, 4)], [0x81, 0x80 | 126, 1, 44]);
	const huge = encodeFrame(2, new Uint8Array(70000), mask);
	assert.equal(huge[1], 0x80 | 127);
	assert.equal(huge.length, 2 + 8 + 4 + 70000);
});

function serverFrame(fin: boolean, opcode: number, payload: Uint8Array): Uint8Array {
	const len = payload.length;
	const head = len < 126 ? [len] : len < 65536 ? [126, len >> 8, len & 255] : [127, 0, 0, 0, 0, (len >>> 24) & 255, (len >>> 16) & 255, (len >>> 8) & 255, len & 255];
	return new Uint8Array([(fin ? 0x80 : 0) | opcode, ...head, ...payload]);
}

test("server frames are read across chunk boundaries and fragments", () => {
	const r = new FrameReader();
	const a = serverFrame(false, 1, enc.encode("hel"));
	const b = serverFrame(true, 0, enc.encode("lo"));
	const big = serverFrame(true, 1, new Uint8Array(70000).fill(65));
	const all = new Uint8Array([...a, ...b, ...big]);
	const out: string[] = [];
	for (let i = 0; i < all.length; i += 7) {
		r.push(all.slice(i, i + 7));
		for (let m; (m = r.next()); ) out.push(dec.decode(m.payload));
	}
	assert.equal(out[0], "hello");
	assert.equal(out[1].length, 70000);
});

test("pings are surfaced and oversized frames refused", () => {
	const r = new FrameReader();
	r.push(serverFrame(true, 9, enc.encode("p")));
	assert.equal(r.next()?.opcode, 9);
	const r2 = new FrameReader();
	r2.push(new Uint8Array([0x82, 127, 0, 0, 0, 1, 0, 0, 0, 0]));
	assert.throws(() => r2.next(), /too large/);
});

test("the handshake asks for an upgrade and the reply must be 101", () => {
	const req = handshakeRequest("/devtools/page/ABC", 9222, "dGhlIHNhbXBsZSBub25jZQ==");
	assert.match(req, /^GET \/devtools\/page\/ABC HTTP\/1\.1\r\n/);
	assert.match(req, /upgrade: websocket\r\n/i);
	assert.match(req, /sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n/i);
	const ok = readHandshake(new Uint8Array([...enc.encode("HTTP/1.1 101 WebSocket Protocol Handshake\r\nUpgrade: WebSocket\r\n\r\n"), 0x81, 0x01, 0x78]));
	assert.deepEqual(ok && [...ok.rest], [0x81, 1, 0x78]);
	assert.equal(readHandshake(enc.encode("HTTP/1.1 101 Switch")), null, "needs more bytes");
	assert.throws(() => readHandshake(enc.encode("HTTP/1.1 403 Forbidden\r\n\r\n")), /403/);
	assert.throws(() => handshakeRequest("/x\r\nEvil: 1", 9222, "k"));
});
