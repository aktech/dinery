/** Where the wasm client is, by its content hash: set by build.mjs. */
declare const __DINE_WASM__: string;
/** The demo model's worker, as a path from the script that starts it: set by build.mjs. */
declare const __DINE_LLM_WORKER__: string;
/** The ONNX Runtime builds the demo model's worker runs on, beside it: set by build.mjs. */
declare const __DINE_ORT__: { gpu: { mjs: string; wasm: string }; cpu: { mjs: string; wasm: string } };
