// The Add a credential form as data: what it sends dined, and what is wrong
// with it before it is sent. dined checks the same rules (vault.rs `check`);
// cred-add-cases.json holds the cases both sides must agree on.

import { CRED_PRESETS } from "./cred-presets.ts";
import type { Request } from "./types";

export interface CredForm {
	kind: string;
	name: string;
	/** The variable, hosts and headers as typed; a preset's when left out. Hosts by commas, spaces or lines; headers by commas or lines. */
	env?: string;
	hosts?: string;
	headers?: string;
	value: string;
	/** Keep the value stored under `name`: change only where it goes. */
	keep?: boolean;
}

export type CredField = "name" | "env" | "hosts" | "headers" | "value";

const hostList = (s: string) => s.split(/[\s,]+/).filter(Boolean);
const headerList = (s: string) => s.split(/[,\n]/).map((h) => h.trim()).filter(Boolean);

/** The variable, hosts and headers the form stands for. */
export function credFields(f: CredForm): { env: string; hosts: string[]; headers: string[] } {
	const p = CRED_PRESETS[f.kind];
	return {
		env: f.env !== undefined ? f.env.trim() : (p?.env ?? ""),
		hosts: f.hosts !== undefined ? hostList(f.hosts) : (p?.hosts ?? []),
		headers: f.headers !== undefined ? headerList(f.headers) : (p?.headers ?? []),
	};
}

/** The `cred_add` request, the same one `dine cred add` sends. Without a value it keeps the stored one. */
export function credAddRequest(f: CredForm): Extract<Request, { op: "cred_add" }> {
	const { env, hosts, headers } = credFields(f);
	return { op: "cred_add", name: f.name.trim(), env, hosts, ...(f.keep ? {} : { value: f.value.trim() }), headers };
}

const SUFFIXES = ["_TOKEN", "_API_KEY", "_KEY", "_SECRET", "_PASSWORD", "_PAT"];
const FORBIDDEN_PREFIXES = ["LD_", "DYLD_", "GCONV", "SSL_", "MSB_", "DINE_", "NODE_", "RUST_", "PYTHON", "MALLOC_", "GLIBC_"];

const nameOk = (n: string) => /^[a-z0-9][a-z0-9-]{0,39}$/.test(n);
const envOk = (e: string) =>
	/^[A-Z_][A-Z0-9_]{0,63}$/.test(e) && SUFFIXES.some((s) => e.endsWith(s) && e.length > s.length) && !FORBIDDEN_PREFIXES.some((p) => e.startsWith(p));
const label = /^(?!-)[a-z0-9-]{1,63}(?<!-)$/;
/** A domain name, or `*.` and one with at least two labels; never an address. */
const hostOk = (h: string) => {
	const name = h.startsWith("*.") ? h.slice(2) : h;
	const labels = name.split(".");
	return name.length <= 253 && labels.length >= 2 && labels.every((l) => label.test(l)) && !/^\d+$/.test(labels[labels.length - 1]);
};
const headerOk = (h: string) => /^[A-Za-z0-9_-]{1,64}$/.test(h);

/** What is wrong with the form, at the first field that is wrong, or null. */
export function formProblem(f: CredForm): { field: CredField; message: string } | null {
	const { env, hosts, headers } = credFields(f);
	const name = f.name.trim();
	if (!nameOk(name)) return { field: "name", message: "Use a-z, 0-9 and -, up to 40 characters, not starting with -." };
	if (!envOk(env)) return { field: "env", message: `Use capitals, digits and _, ending in ${SUFFIXES.join(", ")}. Not LD_, NODE_, DINE_ and other settings prefixes.` };
	if (hosts.length === 0) return { field: "hosts", message: "Name at least one host the real value may go to." };
	const host = hosts.find((h) => !hostOk(h.toLowerCase()));
	if (host) return { field: "hosts", message: `${host} is not a host name. Use a name like api.example.com, or *.example.com for all under it.` };
	const header = headers.find((h) => !headerOk(h));
	if (header) return { field: "headers", message: `${header} is not a header name. Use letters, digits, - and _, like Authorization or X-API-Key.` };
	if (!f.keep && !f.value.trim()) return { field: "value", message: "Paste the token." };
	return null;
}
