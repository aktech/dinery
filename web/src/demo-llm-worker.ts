// The demo agent's model, in a worker of its own: one copy for every demo terminal on the page (the landing page's
// hero and phones all connect to the same shared worker). transformers.js runs it on WebGPU when the GPU can do
// half-precision maths, else on the CPU through WebAssembly. Each runs on its own build of ONNX Runtime, both served
// from beside this script; only the weights come from Hugging Face, kept in Cache Storage for the next visit.
import { env, pipeline, TextStreamer, type TextGenerationPipeline } from "@huggingface/transformers";
import type { ChatMessage } from "./demo-llm.ts";

/** LFM2.5-350M: about 260 MB for WebGPU (q4f16), 300 MB for WebAssembly (q4). */
const MODEL = "onnx-community/LFM2.5-350M-ONNX";

export type ToWorker = { type: "load"; cpuOnly: boolean } | { type: "generate"; id: number; messages: ChatMessage[] };
export type FromWorker =
	| { type: "progress"; loaded: number; total: number }
	| { type: "ready" }
	| { type: "failed"; why: string; gpu: boolean }
	| { type: "text"; id: number; piece: string }
	| { type: "done"; id: number }
	| { type: "error"; id: number; why: string };

let model: Promise<TextGenerationPipeline> | null = null;
/** True when this worker chose WebGPU, so a failure can be retried on the CPU in a worker of its own. */
let gpu = false;
const waiting = new Set<MessagePort>();
let turns = Promise.resolve();

const here = (file: string) => new URL(file, self.location.href).href;

async function load(cpuOnly: boolean): Promise<TextGenerationPipeline> {
	const nav = self.navigator as Navigator & { gpu?: { requestAdapter(): Promise<{ features: Set<string> } | null> } };
	const adapter = cpuOnly ? null : await nav.gpu?.requestAdapter().catch(() => null);
	gpu = !!adapter?.features.has("shader-f16");
	const ort = gpu ? __DINE_ORT__.gpu : __DINE_ORT__.cpu;
	env.allowLocalModels = false;
	env.backends.onnx.wasm!.wasmPaths = { mjs: here(ort.mjs), wasm: here(ort.wasm) };
	const gen = await pipeline("text-generation", MODEL, {
		device: gpu ? "webgpu" : "wasm",
		dtype: gpu ? "q4f16" : "q4",
		progress_callback: (p) => {
			if (p.status === "progress_total") for (const port of waiting) port.postMessage({ type: "progress", loaded: p.loaded, total: p.total } satisfies FromWorker);
		},
	});
	return gen as TextGenerationPipeline;
}

function serve(port: MessagePort) {
	port.onmessage = async (e: MessageEvent<ToWorker>) => {
		const m = e.data;
		if (m.type === "load") {
			waiting.add(port);
			model ??= load(m.cpuOnly);
			try {
				await model;
				port.postMessage({ type: "ready" } satisfies FromWorker);
			} catch (err) {
				port.postMessage({ type: "failed", why: String(err), gpu } satisfies FromWorker);
			} finally {
				waiting.delete(port);
			}
			return;
		}
		// One reply at a time: the terminals share one model.
		turns = turns.then(async () => {
			try {
				const gen = await model!;
				const streamer = new TextStreamer(gen.tokenizer, {
					skip_prompt: true,
					skip_special_tokens: true,
					callback_function: (piece: string) => port.postMessage({ type: "text", id: m.id, piece } satisfies FromWorker),
				});
				await gen(m.messages, { max_new_tokens: 160, do_sample: false, repetition_penalty: 1.05, streamer });
				port.postMessage({ type: "done", id: m.id } satisfies FromWorker);
			} catch (err) {
				port.postMessage({ type: "error", id: m.id, why: String(err) } satisfies FromWorker);
			}
		});
	};
}

// A shared worker hears from each page that connects; a dedicated one (where shared workers are missing) from its own.
const scope = self as unknown as { onconnect?: unknown };
if ("onconnect" in self) scope.onconnect = (e: MessageEvent) => serve(e.ports[0]);
else serve(self as unknown as MessagePort);
