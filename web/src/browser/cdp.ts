// The DevTools protocol of the sandbox's Chrome, spoken by the app itself
// through an authenticated tunnel. dined only pipes the bytes.

import type { Dine } from "../dine";
import type { MachineInfo } from "../types";
import { encodeRequest, readResponse } from "../preview/http";
import { FrameReader, handshakeRequest, readHandshake, textFrame } from "./ws";

type Handler = (params: any) => void;

export class Cdp {
	private next = 1;
	private pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void }>();
	private handlers = new Map<string, Handler>();
	closed = false;
	onClose: (() => void) | null = null;

	private constructor(
		private write: (b: Uint8Array) => Promise<void>,
		private release: () => void,
	) {}

	/** Ends the tunnel, which frees its slot on the machine. */
	close() {
		if (this.closed) return;
		this.closed = true;
		this.release();
	}

	/** Opens the first page target of the Chrome on `port` in a workspace. */
	static async open(dine: Dine, m: MachineInfo, workspace: string, port: number): Promise<Cdp> {
		const list = await httpGet(dine, m, workspace, port, "/json/list");
		const page = (JSON.parse(list) as { type: string; webSocketDebuggerUrl?: string }[]).find((t) => t.type === "page" && t.webSocketDebuggerUrl);
		if (!page) throw new Error("the browser has no page open");
		const path = new URL(page.webSocketDebuggerUrl!).pathname;
		const t = await dine.tunnel(m, workspace, port);
		const key = btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(16))));
		await t.write(new TextEncoder().encode(handshakeRequest(path, port, key)));
		let buf: Uint8Array = new Uint8Array(0);
		let shook: { rest: Uint8Array } | null = null;
		while (!shook) {
			const chunk = await t.read();
			if (!chunk) throw new Error("the browser closed the connection");
			buf = concat(buf, chunk);
			shook = readHandshake(buf);
		}
		const cdp = new Cdp(
			(b) => t.write(b),
			() => void t.close().catch(() => {}),
		);
		const reader = new FrameReader();
		reader.push(shook.rest);
		void (async () => {
			try {
				for (;;) {
					for (let msg; (msg = reader.next()); ) {
						if (msg.opcode === 1) cdp.dispatch(JSON.parse(new TextDecoder().decode(msg.payload)));
						else if (msg.opcode === 8) throw new Error("closed");
					}
					const chunk = await t.read();
					if (!chunk) break;
					reader.push(chunk);
				}
			} catch {}
			// Only now is the tunnel no longer borrowed by a pending read.
			t.free();
			cdp.closed = true;
			for (const p of cdp.pending.values()) p.reject(new Error("the browser connection closed"));
			cdp.onClose?.();
		})();
		return cdp;
	}

	private dispatch(m: { id?: number; result?: any; error?: { message: string }; method?: string; params?: any }) {
		if (m.id !== undefined) {
			const p = this.pending.get(m.id);
			this.pending.delete(m.id);
			if (m.error) p?.reject(new Error(m.error.message));
			else p?.resolve(m.result);
		} else if (m.method) {
			this.handlers.get(m.method)?.(m.params);
		}
	}

	on(method: string, h: Handler) {
		this.handlers.set(method, h);
	}

	send(method: string, params: object = {}): Promise<any> {
		const id = this.next++;
		return new Promise((resolve, reject) => {
			this.pending.set(id, { resolve, reject });
			this.write(textFrame(JSON.stringify({ id, method, params }))).catch(reject);
		});
	}
}

async function httpGet(dine: Dine, m: MachineInfo, workspace: string, port: number, path: string): Promise<string> {
	const t = await dine.tunnel(m, workspace, port);
	await t.write(encodeRequest("GET", path, [], null, port));
	const r = await readResponse(async () => (await t.read()) ?? undefined);
	if (r.status !== 200) throw new Error(`the browser answered ${r.status}`);
	let text = "";
	const reader = r.body.getReader();
	for (;;) {
		const { value, done } = await reader.read();
		if (done) break;
		text += new TextDecoder().decode(value, { stream: true });
	}
	t.free();
	return text;
}

function concat(a: Uint8Array, b: Uint8Array): Uint8Array {
	const out = new Uint8Array(a.length + b.length);
	out.set(a);
	out.set(b, a.length);
	return out;
}
