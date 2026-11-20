// HTTP/1.1 over a raw tunnel to a port in the sandbox. Everything that comes
// back was written by code in the sandbox, so parsing is strict and bounded.

const enc = new TextEncoder();
const dec = new TextDecoder();

const MAX_HEAD = 64 * 1024;
const TOKEN = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/;
const DROP_REQUEST = new Set(["host", "connection", "keep-alive", "proxy-connection", "transfer-encoding", "upgrade", "te", "content-length", "accept-encoding"]);
const DROP_RESPONSE = new Set(["connection", "keep-alive", "transfer-encoding", "content-length", "content-encoding"]);

function safe(s: string): boolean {
	return !/[\r\n\0]/.test(s);
}

export function encodeRequest(method: string, path: string, headers: [string, string][], body: Uint8Array | null, port: number): Uint8Array {
	if (!TOKEN.test(method) || !path.startsWith("/") || !safe(path) || / /.test(path)) throw new Error("bad request line");
	let head = `${method} ${path} HTTP/1.1\r\nhost: localhost:${port}\r\nconnection: close\r\naccept-encoding: identity\r\n`;
	for (const [k, v] of headers) {
		const name = k.toLowerCase();
		if (DROP_REQUEST.has(name)) continue;
		if (!TOKEN.test(name) || !safe(v)) throw new Error(`bad header ${name}`);
		head += `${name}: ${v}\r\n`;
	}
	if (body) head += `content-length: ${body.length}\r\n`;
	head += "\r\n";
	const h = enc.encode(head);
	if (!body) return h;
	const out = new Uint8Array(h.length + body.length);
	out.set(h);
	out.set(body, h.length);
	return out;
}

export interface Parsed {
	status: number;
	statusText: string;
	headers: [string, string][];
	body: ReadableStream<Uint8Array>;
}

type Read = () => Promise<Uint8Array | undefined>;

function concat(a: Uint8Array, b: Uint8Array): Uint8Array {
	const out = new Uint8Array(a.length + b.length);
	out.set(a);
	out.set(b, a.length);
	return out;
}

function indexOf(buf: Uint8Array, seq: number[], from = 0): number {
	outer: for (let i = from; i <= buf.length - seq.length; i++) {
		for (let j = 0; j < seq.length; j++) if (buf[i + j] !== seq[j]) continue outer;
		return i;
	}
	return -1;
}

const CRLF = [13, 10];
const CRLFCRLF = [13, 10, 13, 10];

export async function readResponse(read: Read): Promise<Parsed> {
	let buf: Uint8Array = new Uint8Array(0);
	let end: number;
	while ((end = indexOf(buf, CRLFCRLF)) < 0) {
		if (buf.length > MAX_HEAD) throw new Error("response head too large");
		const chunk = await read();
		if (!chunk) throw new Error("connection closed before the response head");
		buf = concat(buf, chunk);
	}
	if (end > MAX_HEAD) throw new Error("response head too large");
	const lines = dec.decode(buf.subarray(0, end)).split("\r\n");
	const m = /^HTTP\/1\.[01] (\d{3})(?: (.*))?$/.exec(lines[0]);
	if (!m) throw new Error("not an HTTP response");
	const all: [string, string][] = [];
	for (const line of lines.slice(1)) {
		const i = line.indexOf(":");
		const name = line.slice(0, i).trim().toLowerCase();
		if (i <= 0 || !TOKEN.test(name)) throw new Error("bad response header");
		all.push([name, line.slice(i + 1).trim()]);
	}
	const get = (n: string) => all.find(([k]) => k === n)?.[1];
	const rest = buf.subarray(end + 4);
	const chunked = /chunked/i.test(get("transfer-encoding") ?? "");
	const length = get("content-length");
	const body = chunked ? dechunk(rest, read) : length !== undefined ? limited(rest, read, Number(length)) : untilClose(rest, read);
	return {
		status: Number(m[1]),
		statusText: m[2] ?? "",
		headers: all.filter(([k]) => !DROP_RESPONSE.has(k)),
		body,
	};
}

function untilClose(first: Uint8Array, read: Read): ReadableStream<Uint8Array> {
	let pending: Uint8Array | null = first.length ? first : null;
	return new ReadableStream({
		async pull(c) {
			const chunk = pending ?? (await read());
			pending = null;
			if (chunk) c.enqueue(chunk);
			else c.close();
		},
	});
}

function limited(first: Uint8Array, read: Read, total: number): ReadableStream<Uint8Array> {
	if (!Number.isSafeInteger(total) || total < 0) throw new Error("bad content-length");
	let left = total;
	let pending: Uint8Array | null = first.length ? first : null;
	return new ReadableStream({
		async pull(c) {
			if (left === 0) return c.close();
			const chunk = pending ?? (await read());
			pending = null;
			if (!chunk) return c.error(new Error("connection closed mid-body"));
			const part = chunk.subarray(0, left);
			left -= part.length;
			c.enqueue(part);
			if (left === 0) c.close();
		},
	});
}

function dechunk(first: Uint8Array, read: Read): ReadableStream<Uint8Array> {
	let buf = first;
	const fill = async () => {
		const chunk = await read();
		if (!chunk) throw new Error("connection closed mid-body");
		buf = concat(buf, chunk);
	};
	return new ReadableStream({
		async pull(c) {
			let nl: number;
			while ((nl = indexOf(buf, CRLF)) < 0) {
				if (buf.length > 1024) throw new Error("bad chunk size line");
				await fill();
			}
			const size = parseInt(dec.decode(buf.subarray(0, nl)).split(";")[0].trim(), 16);
			if (!Number.isSafeInteger(size) || size < 0) throw new Error("bad chunk size");
			buf = buf.subarray(nl + 2);
			if (size === 0) return c.close();
			while (buf.length < size + 2) await fill();
			c.enqueue(buf.slice(0, size));
			buf = buf.subarray(size + 2);
		},
	});
}
