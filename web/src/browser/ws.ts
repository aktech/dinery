// A small WebSocket client (RFC 6455) over a raw byte tunnel, enough for
// the DevTools protocol of the sandbox's Chrome.

const enc = new TextEncoder();
const MAX_FRAME = 16 * 1024 * 1024;

export function encodeFrame(opcode: number, payload: Uint8Array, mask: Uint8Array): Uint8Array {
	const len = payload.length;
	const head = len < 126 ? [0x80 | len] : len < 65536 ? [0x80 | 126, len >> 8, len & 255] : [0x80 | 127, 0, 0, 0, 0, (len >>> 24) & 255, (len >>> 16) & 255, (len >>> 8) & 255, len & 255];
	const out = new Uint8Array(1 + head.length + 4 + len);
	out[0] = 0x80 | opcode;
	out.set(head, 1);
	out.set(mask, 1 + head.length);
	const at = 1 + head.length + 4;
	for (let i = 0; i < len; i++) out[at + i] = payload[i] ^ mask[i & 3];
	return out;
}

export interface Message {
	opcode: number;
	payload: Uint8Array;
}

export class FrameReader {
	private buf = new Uint8Array(0);
	private parts: Uint8Array[] = [];
	private partOpcode = 0;

	push(b: Uint8Array) {
		const n = new Uint8Array(this.buf.length + b.length);
		n.set(this.buf);
		n.set(b, this.buf.length);
		this.buf = n;
	}

	/** The next complete message, or null until more bytes arrive. */
	next(): Message | null {
		for (;;) {
			const b = this.buf;
			if (b.length < 2) return null;
			const fin = (b[0] & 0x80) !== 0;
			const opcode = b[0] & 0x0f;
			const masked = (b[1] & 0x80) !== 0;
			let len = b[1] & 0x7f;
			let at = 2;
			if (len === 126) {
				if (b.length < 4) return null;
				len = (b[2] << 8) | b[3];
				at = 4;
			} else if (len === 127) {
				if (b.length < 10) return null;
				if (b[2] || b[3] || b[4] || b[5]) throw new Error("frame too large");
				len = ((b[6] << 24) >>> 0) + (b[7] << 16) + (b[8] << 8) + b[9];
				at = 10;
			}
			if (len > MAX_FRAME) throw new Error("frame too large");
			const maskAt = at;
			if (masked) at += 4;
			if (b.length < at + len) return null;
			const payload = b.slice(at, at + len);
			if (masked) for (let i = 0; i < len; i++) payload[i] ^= b[maskAt + (i & 3)];
			this.buf = b.slice(at + len);
			if (opcode >= 8) return { opcode, payload };
			if (opcode !== 0) this.partOpcode = opcode;
			this.parts.push(payload);
			if (this.parts.reduce((n, p) => n + p.length, 0) > MAX_FRAME) throw new Error("message too large");
			if (!fin) continue;
			const total = this.parts.reduce((n, p) => n + p.length, 0);
			const whole = new Uint8Array(total);
			let o = 0;
			for (const p of this.parts) {
				whole.set(p, o);
				o += p.length;
			}
			this.parts = [];
			return { opcode: this.partOpcode, payload: whole };
		}
	}
}

export function handshakeRequest(path: string, port: number, key: string): string {
	if (!path.startsWith("/") || /[\r\n ]/.test(path)) throw new Error("bad path");
	return `GET ${path} HTTP/1.1\r\nhost: localhost:${port}\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: ${key}\r\nsec-websocket-version: 13\r\n\r\n`;
}

/** Parses the server's reply. Returns null until the head is complete. */
export function readHandshake(buf: Uint8Array): { rest: Uint8Array } | null {
	for (let i = 0; i + 3 < buf.length; i++) {
		if (buf[i] === 13 && buf[i + 1] === 10 && buf[i + 2] === 13 && buf[i + 3] === 10) {
			const head = new TextDecoder().decode(buf.slice(0, i));
			const status = head.split("\r\n")[0];
			if (!/^HTTP\/1\.1 101 /.test(status)) throw new Error(`no WebSocket upgrade: ${status}`);
			return { rest: buf.slice(i + 4) };
		}
	}
	if (buf.length > 16 * 1024) throw new Error("handshake reply too large");
	return null;
}

export function textFrame(s: string): Uint8Array {
	const mask = crypto.getRandomValues(new Uint8Array(4));
	return encodeFrame(1, enc.encode(s), mask);
}
