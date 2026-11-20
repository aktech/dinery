// Files dropped or pasted into the app: sent to a machine in pieces with
// `file_upload`, then written into a sandbox by `file_place` or a new
// agent's `new`. The machine names each by its SHA-256 and checks it.

import type { Request, Response } from "./types";

/** One request's share of a file, before base64: crates/dine-proto files::CHUNK. */
export const CHUNK = 2 * 1024 * 1024;

/** A file as a request names it, once uploaded. */
export interface Attachment {
	name: string;
	sha256: string;
	size: number;
}

/** A file to send: a browser File, or anything with its name, size and bytes. */
export interface Outgoing {
	name: string;
	size: number;
	bytes(): Promise<Uint8Array>;
}

function base64(b: Uint8Array): string {
	let s = "";
	for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
	return btoa(s);
}

async function sha256(b: Uint8Array): Promise<string> {
	// Browsers give SubtleCrypto only to https and loopback pages, not to a
	// phone on the machine's LAN address (`dine lan-app`).
	if (!globalThis.crypto?.subtle) throw new Error("this page has no https, so the browser cannot send files from it. Use the iPhone app or an https address.");
	const d = new Uint8Array(await crypto.subtle.digest("SHA-256", b as BufferSource));
	return Array.from(d, (x) => x.toString(16).padStart(2, "0")).join("");
}

/** Sends each file, a piece per request, in order. `progress` hears the bytes
 * sent of all of them. A refusal throws, naming the file. */
export async function uploadFiles(send: (r: Request) => Promise<Response>, files: Outgoing[], progress: (done: number, total: number) => void): Promise<Attachment[]> {
	const total = files.reduce((n, f) => n + f.size, 0);
	let done = 0;
	const out: Attachment[] = [];
	for (const f of files) {
		const body = await f.bytes();
		const hash = await sha256(body).catch((e: Error) => {
			throw new Error(`${f.name}: ${e.message}`);
		});
		let offset = 0;
		do {
			const piece = body.subarray(offset, offset + CHUNK);
			const r = await send({ op: "file_upload", sha256: hash, size: body.length, offset, data: base64(piece) });
			if (r.result === "error") throw new Error(`${f.name}: ${r.message}`);
			if (r.result !== "ok") throw new Error(`${f.name}: unexpected reply ${r.result}`);
			offset += piece.length;
			done += piece.length;
			progress(done, total);
		} while (offset < body.length);
		out.push({ name: f.name, sha256: hash, size: body.length });
	}
	return out;
}

/** What is typed into the agent's input for these paths: spaced from what is
 * already there, shell-quoted only when needed, and never a line ending, so
 * nothing is sent until the person presses Enter. */
export function typedPaths(paths: string[]): string {
	if (paths.length === 0) return "";
	const q = (p: string) => {
		const clean = p.replace(/[\r\n\x00-\x1f\x7f]/g, "");
		return /^[A-Za-z0-9_./-]+$/.test(clean) ? clean : `'${clean.replace(/'/g, `'\\''`)}'`;
	};
	return ` ${paths.map(q).join(" ")} `;
}

const EXT: Record<string, string> = { "image/png": "png", "image/jpeg": "jpg", "image/gif": "gif", "image/webp": "webp", "image/svg+xml": "svg", "application/pdf": "pdf", "text/plain": "txt" };

/** A file's name, or one from its type for a pasted image (browsers call every screenshot "image.png"). */
export function pastedName(f: { name: string; type: string }): string {
	if (f.name && f.name !== "image.png") return f.name;
	const ext = EXT[f.type];
	return ext ? `pasted.${ext}` : "pasted";
}

interface FileLike {
	name: string;
	type: string;
	size: number;
	arrayBuffer?: () => Promise<ArrayBuffer>;
}

/** The files of a drop or a paste (DataTransfer), each with a usable name;
 * none for a paste of text. */
export function filesOf(d: { items?: ArrayLike<{ kind: string; getAsFile(): unknown }>; files?: ArrayLike<unknown> }): Outgoing[] {
	const found: FileLike[] = [];
	if (d.items && d.items.length > 0) {
		for (const it of Array.from(d.items)) {
			const f = it.kind === "file" ? (it.getAsFile() as FileLike | null) : null;
			if (f) found.push(f);
		}
	} else if (d.files) found.push(...(Array.from(d.files) as FileLike[]));
	return found.map((f) => ({ name: pastedName(f), size: f.size, bytes: async () => new Uint8Array(await f.arrayBuffer!()) }));
}

/** Whether a drag carries files, not text or a link. */
export function dragHasFiles(d: { types?: ArrayLike<string> } | null): boolean {
	return !!d?.types && Array.from(d.types).includes("Files");
}

/** "3.4 MB", "820 KB": a size as people read it. */
export function sizeText(n: number): string {
	if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
	if (n >= 1024) return `${Math.round(n / 1024)} KB`;
	return `${n} B`;
}
