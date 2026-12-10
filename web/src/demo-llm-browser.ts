// The demo agent's model as the demo terminal reaches it: a worker (demo-llm-worker.ts) started on the first message
// a visitor sends, never before. Every demo terminal in every frame of the site shares one shared worker, so one copy
// of the model; a browser without shared workers starts a worker per page.
import { modelFits, type ChatMessage, type DemoModel } from "./demo-llm.ts";
import type { FromWorker, ToWorker } from "./demo-llm-worker.ts";

type Port = { postMessage(m: ToWorker): void; onmessage: ((e: MessageEvent<FromWorker>) => void) | null };
type Failed = { why: string; gpu: boolean };

/** The worker, beside this script under assets/. Missing (the dine binary leaves it out), it fails at once. */
function connect(cpuOnly: boolean, failed: (why: string) => void): Port {
	const url = new URL(__DINE_LLM_WORKER__, import.meta.url);
	const name = cpuOnly ? "dine-demo-llm-cpu" : "dine-demo-llm";
	if (typeof SharedWorker !== "undefined") {
		const w = new SharedWorker(url, { type: "module", name });
		w.onerror = () => failed("the model's worker did not start");
		return w.port;
	}
	const w = new Worker(url, { type: "module", name });
	w.onerror = () => failed("the model's worker did not start");
	return w;
}

class WorkerModel implements DemoModel {
	private port: Port | null = null;
	private ready: Promise<void> | null = null;
	private listeners = new Set<(loaded: number, total: number) => void>();
	private replies = new Map<number, { text: (piece: string) => void; ok: () => void; no: (e: Error) => void }>();
	private next = 0;

	load(progress: (loaded: number, total: number) => void): Promise<void> {
		this.listeners.add(progress);
		// WebGPU first; if it fails there, once more on the CPU, in a worker whose WebAssembly build can.
		this.ready ??= this.start(false).catch((e: Failed) => (e.gpu ? this.start(true) : Promise.reject(e)));
		return this.ready.catch((e: Failed) => Promise.reject(new Error(e.why))).finally(() => this.listeners.delete(progress));
	}

	generate(messages: ChatMessage[], text: (piece: string) => void): Promise<void> {
		return new Promise((ok, no) => {
			const id = this.next++;
			this.replies.set(id, { text, ok, no });
			this.port!.postMessage({ type: "generate", id, messages });
		});
	}

	private start(cpuOnly: boolean): Promise<void> {
		return new Promise((ok, no: (e: Failed) => void) => {
			const port = connect(cpuOnly, (why) => no({ why, gpu: false }));
			this.port = port;
			port.onmessage = ({ data: m }) => {
				if (m.type === "progress") for (const l of this.listeners) l(m.loaded, m.total);
				else if (m.type === "ready") ok();
				else if (m.type === "failed") no({ why: m.why, gpu: m.gpu });
				else {
					const r = this.replies.get(m.id);
					if (!r) return;
					if (m.type === "text") return r.text(m.piece);
					this.replies.delete(m.id);
					if (m.type === "done") r.ok();
					else r.no(new Error(m.why));
				}
			};
			port.postMessage({ type: "load", cpuOnly });
		});
	}
}

let shared: DemoModel | null | undefined;

/** This page's model, or null where it would not fit (a phone with little memory, or one that does not say). */
export function browserModel(): DemoModel | null {
	if (shared !== undefined) return shared;
	const nav = navigator as Navigator & { deviceMemory?: number };
	shared = modelFits({ userAgent: nav.userAgent, deviceMemory: nav.deviceMemory, maxTouchPoints: nav.maxTouchPoints ?? 0 }) ? new WorkerModel() : null;
	return shared;
}
