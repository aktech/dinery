import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { CHUNK, filesOf, pastedName, typedPaths, uploadFiles } from "./files.ts";
import type { Request, Response } from "./types.ts";

const bytes = (n: number) => Uint8Array.from({ length: n }, (_, i) => i % 251);
const file = (name: string, b: Uint8Array) => ({ name, size: b.length, bytes: async () => b });
const unbase64 = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

test("a file goes up in pieces, in order, named by its SHA-256, and comes back as an attachment", async () => {
	const body = bytes(CHUNK * 2 + 5);
	const sent: Extract<Request, { op: "file_upload" }>[] = [];
	const send = async (r: Request): Promise<Response> => {
		if (r.op !== "file_upload") throw new Error(r.op);
		sent.push(r);
		return { result: "ok" };
	};
	const progress: number[] = [];
	const got = await uploadFiles(send, [file("shot.png", body)], (done, total) => {
		assert.equal(total, body.length);
		progress.push(done);
	});
	const sha = createHash("sha256").update(body).digest("hex");
	assert.deepEqual(got, [{ name: "shot.png", sha256: sha, size: body.length }]);
	assert.deepEqual(
		sent.map((r) => [r.offset, r.size, r.sha256]),
		[
			[0, body.length, sha],
			[CHUNK, body.length, sha],
			[CHUNK * 2, body.length, sha],
		],
	);
	const joined = new Uint8Array(sent.flatMap((r) => [...unbase64(r.data)]));
	assert.deepEqual(joined, body);
	assert.deepEqual(progress, [CHUNK, CHUNK * 2, body.length]);
});

test("an empty file still sends one piece, so the machine keeps it", async () => {
	const sent: Request[] = [];
	await uploadFiles(async (r) => (sent.push(r), { result: "ok" }), [file("empty.txt", new Uint8Array())], () => {});
	assert.equal(sent.length, 1);
});

test("progress counts every file of a drop together", async () => {
	const seen: [number, number][] = [];
	await uploadFiles(async () => ({ result: "ok" }), [file("a", bytes(10)), file("b", bytes(30))], (d, t) => seen.push([d, t]));
	assert.deepEqual(seen, [
		[10, 40],
		[40, 40],
	]);
});

test("a refusal stops the upload and names the file", async () => {
	let calls = 0;
	const send = async (): Promise<Response> => (calls++, { result: "error", message: "the file is 72 MB; this machine takes files up to 50 MB" });
	await assert.rejects(uploadFiles(send, [file("movie.mov", bytes(CHUNK * 3)), file("b.txt", bytes(3))], () => {}), /movie\.mov: the file is 72 MB; this machine takes files up to 50 MB/);
	assert.equal(calls, 1);
});

test("on a page without https (a phone on the LAN app) a file is refused in plain words, and nothing is sent", async () => {
	const real = Object.getOwnPropertyDescriptor(globalThis, "crypto");
	assert.ok(real?.get);
	// What a browser gives a plain http page: random numbers, no SubtleCrypto.
	const { getRandomValues } = real.get.call(globalThis) as Crypto;
	Object.defineProperty(globalThis, "crypto", { value: { getRandomValues }, configurable: true });
	try {
		const sent: Request[] = [];
		await assert.rejects(
			uploadFiles(async (r) => (sent.push(r), { result: "ok" }), [file("shot.png", bytes(10))], () => {}),
			/shot\.png: .*https/,
		);
		assert.equal(sent.length, 0);
	} finally {
		Object.defineProperty(globalThis, "crypto", real);
	}
});

test("paths are typed with spaces around them, quoted only when they need it, never with Enter", () => {
	assert.equal(typedPaths(["/workspace/.dine/uploads/1-a.png"]), " /workspace/.dine/uploads/1-a.png ");
	assert.equal(typedPaths(["/w/1-a.png", "/w/1-b.md"]), " /w/1-a.png /w/1-b.md ");
	assert.equal(typedPaths(["/w/it's here.png"]), ` '/w/it'\\''s here.png' `);
	assert.ok(!typedPaths(["/w/a\r\n"]).includes("\r"));
	assert.equal(typedPaths([]), "");
});

test("a pasted image with no name of its own is named for its type", () => {
	assert.equal(pastedName({ name: "", type: "image/png" }), "pasted.png");
	assert.equal(pastedName({ name: "image.png", type: "image/png" }), "pasted.png");
	assert.equal(pastedName({ name: "", type: "image/jpeg" }), "pasted.jpg");
	assert.equal(pastedName({ name: "", type: "application/x-weird" }), "pasted");
	assert.equal(pastedName({ name: "diagram.svg", type: "image/svg+xml" }), "diagram.svg");
});

test("only files are taken from a drop or paste, and text pastes are left alone", () => {
	const png = { name: "", type: "image/png", size: 3 };
	const items = (...xs: { kind: string; f: unknown }[]) => xs.map((x) => ({ kind: x.kind, getAsFile: () => x.f }));
	assert.deepEqual(filesOf({ items: items({ kind: "string", f: null }) }), []);
	const got = filesOf({ items: items({ kind: "string", f: null }, { kind: "file", f: png }) });
	assert.equal(got.length, 1);
	assert.equal(got[0].name, "pasted.png");
	// A drop with a files list but no items (older Safari).
	const f = { name: "a.txt", type: "text/plain", size: 1 };
	assert.deepEqual(filesOf({ files: [f] }).map((x) => x.name), ["a.txt"]);
});
