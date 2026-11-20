// The bytes of a dine stream, as crates/dine-proto writes them: request and
// response frames (frame.rs) and terminal frames (term.rs).

import type { AgentStatus } from "./types";

export const MAX_FRAME = 4 << 20;

const enc = new TextEncoder();
const dec = new TextDecoder();

/** A 4-byte big-endian length, then JSON. */
export function encodeFrame(msg: unknown): Uint8Array {
	const body = enc.encode(JSON.stringify(msg));
	const out = new Uint8Array(4 + body.length);
	new DataView(out.buffer).setUint32(0, body.length);
	out.set(body, 4);
	return out;
}

function peekLen(buf: Uint8Array, at: number): number | undefined {
	if (buf.length < at + 4) return undefined;
	const len = new DataView(buf.buffer, buf.byteOffset + at, 4).getUint32(0);
	if (len > MAX_FRAME) throw new Error(`frame of ${len} bytes exceeds the ${MAX_FRAME} byte limit`);
	return len;
}

/** Collects bytes that arrive in arbitrary pieces. */
class Buffer {
	protected buf = new Uint8Array(0);

	push(b: Uint8Array) {
		const n = new Uint8Array(this.buf.length + b.length);
		n.set(this.buf);
		n.set(b, this.buf.length);
		this.buf = n;
	}

	protected take(n: number): Uint8Array {
		const out = this.buf.slice(0, n);
		this.buf = this.buf.slice(n);
		return out;
	}
}

export class FrameDecoder extends Buffer {
	/** The next complete frame, or undefined until more bytes arrive. */
	next<T = unknown>(): T | undefined {
		const len = peekLen(this.buf, 0);
		if (len === undefined || this.buf.length < 4 + len) return undefined;
		return JSON.parse(dec.decode(this.take(4 + len).subarray(4)));
	}

	/** Bytes after the last complete frame, for streams that switch to a raw mode. */
	remainder(): Uint8Array {
		return this.take(this.buf.length);
	}
}

export interface AttachHello {
	interactive: boolean;
	cols: number;
	rows: number;
}

export type TermFrame =
	| { kind: "hello"; hello: AttachHello }
	| { kind: "data"; data: Uint8Array }
	| { kind: "resize"; cols: number; rows: number }
	| { kind: "status"; status: AgentStatus }
	| { kind: "exit"; code: number };

const KINDS = ["hello", "data", "resize", "status", "exit"] as const;

/** A kind byte, a 4-byte big-endian length, then the payload. */
export function encodeTermFrame(f: TermFrame): Uint8Array {
	let payload: Uint8Array;
	switch (f.kind) {
		case "hello":
			payload = enc.encode(JSON.stringify(f.hello));
			break;
		case "data":
			payload = f.data;
			break;
		case "resize":
			payload = new Uint8Array(4);
			new DataView(payload.buffer).setUint16(0, f.cols);
			new DataView(payload.buffer).setUint16(2, f.rows);
			break;
		case "status":
			payload = enc.encode(JSON.stringify(f.status));
			break;
		case "exit":
			payload = new Uint8Array(4);
			new DataView(payload.buffer).setInt32(0, f.code);
			break;
	}
	const out = new Uint8Array(5 + payload.length);
	out[0] = KINDS.indexOf(f.kind);
	new DataView(out.buffer).setUint32(1, payload.length);
	out.set(payload, 5);
	return out;
}

export class TermDecoder extends Buffer {
	/** The next complete terminal frame, or undefined until more bytes arrive. */
	next(): TermFrame | undefined {
		if (this.buf.length === 0) return undefined;
		const kind = KINDS[this.buf[0]];
		if (!kind) throw new Error(`unknown terminal frame type ${this.buf[0]}`);
		const len = peekLen(this.buf, 1);
		if (len === undefined || this.buf.length < 5 + len) return undefined;
		if ((kind === "resize" || kind === "exit") && len !== 4) throw new Error(`malformed ${kind} frame`);
		const p = this.take(5 + len).subarray(5);
		const view = new DataView(p.buffer, p.byteOffset, p.length);
		switch (kind) {
			case "hello":
				return { kind, hello: JSON.parse(dec.decode(p)) };
			case "data":
				return { kind, data: p };
			case "resize":
				return { kind, cols: view.getUint16(0), rows: view.getUint16(2) };
			case "status":
				return { kind, status: JSON.parse(dec.decode(p)) };
			case "exit":
				return { kind, code: view.getInt32(0) };
		}
	}
}
