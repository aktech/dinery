// Whether a file is a built wasm iroh client (dine_web_bg.wasm), not a
// placeholder: a bundle with a placeholder loads but can never connect.
// ios/check-web.sh applies the same rule on a Mac.

/** The real client is megabytes; nothing under this is a build of it. */
export const MIN_WASM_BYTES = 256 * 1024;

const MAGIC = [0x00, 0x61, 0x73, 0x6d];

/** Why `bytes` is not a built wasm client, or null when it is one. */
export function wasmProblem(bytes: Uint8Array): string | null {
	if (!MAGIC.every((b, i) => bytes[i] === b)) return "it is not a WebAssembly file";
	if (bytes.length < MIN_WASM_BYTES) return `it is ${bytes.length} bytes, a placeholder, not the built client (at least ${MIN_WASM_BYTES})`;
	return null;
}
