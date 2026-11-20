import { test } from "node:test";
import assert from "node:assert/strict";
import { wasmProblem } from "./wasm-file.ts";

const real = new Uint8Array(400 * 1024);
real.set([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);

test("a built wasm client passes", () => {
	assert.equal(wasmProblem(real), null);
});

test("a placeholder that is only the wasm header is refused", () => {
	assert.match(wasmProblem(real.subarray(0, 8)) ?? "", /8 bytes.*placeholder/);
});

test("a file that is not wasm is refused", () => {
	const text = new TextEncoder().encode("// stub\n".repeat(60_000));
	assert.match(wasmProblem(text) ?? "", /not a WebAssembly file/);
});
