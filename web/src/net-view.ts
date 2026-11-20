// The Network tab's words: each network audit record as the columns of one
// row, the last hour as one sentence, and the per-hour counts by host; and the
// fleet Network page's: every machine's counts per sandbox and host, its
// refusals, and the machines that did not answer.

import { sizeText } from "./artifacts-view.ts";
import type { NetPart, NetRecord } from "./types.ts";

export interface NetLine {
	kind: string;
	host: string;
	/** ip:port, or "" when the record names none. */
	dest: string;
	detail: string;
	blocked: boolean;
}

const HOUR_MS = 3_600_000;

function dest(ip?: string, port?: number): string {
	if (!ip) return "";
	const at = ip.includes(":") ? `[${ip}]` : ip;
	return port ? `${at}:${port}` : at;
}

function duration(ms: number): string {
	if (ms < 1000) return `${ms} ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`;
	const s = Math.round(ms / 1000);
	return s % 60 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${s / 60} min`;
}

/** One record as its row's columns; null for what is not a call (an opening connection, the log's own records). */
export function netLine(r: NetRecord): NetLine | null {
	switch (r.kind) {
		case "http": {
			const said = r.status ? ` ${r.status}` : ", no answer";
			return { kind: "HTTP", host: r.host, dest: dest(r.dst_ip, r.dst_port), detail: `${r.method} ${r.path}${said}${r.credential ? ` · ${r.credential}` : ""}`, blocked: false };
		}
		case "conn": {
			if (r.phase !== "close") return null;
			const parts = [`${sizeText(r.up)} up`, `${sizeText(r.down)} down`, duration(r.dur_ms), ...(r.error ? [r.error] : [])];
			return { kind: r.proto.toUpperCase(), host: r.host ?? "", dest: dest(r.dst_ip, r.dst_port), detail: parts.join(", "), blocked: false };
		}
		case "dns":
			return { kind: "DNS", host: r.qname, dest: "", detail: [r.qtype, r.rcode, r.answers.join(", ")].filter(Boolean).join(" "), blocked: false };
		case "blocked": {
			const what = [r.method, r.path].filter(Boolean).join(" ");
			return { kind: "Blocked", host: r.host ?? "", dest: dest(r.dst_ip, r.dst_port), detail: `${what ? `${what}: ` : ""}${r.reason}, refused by ${r.by}`, blocked: true };
		}
		default:
			return null;
	}
}

/** Every machine's calls, newest first. */
export function netRows(parts: NetPart[]): { at_ms: number; line: NetLine }[] {
	return parts
		.flatMap((p) => p.records.flatMap((r) => {
			const line = netLine(r);
			return line ? [{ at_ms: r.at_ms, line }] : [];
		}))
		.sort((a, b) => b.at_ms - a.at_ms);
}

/** The calls behind one table row, newest first, and when the first and last were made. An empty sandbox or host
 * (a row grouped by the other) matches every one. A DNS lookup counts for the host it asked about. */
export function rowCalls(parts: NetPart[], row: { sandbox: string; host: string }): { calls: { at_ms: number; line: NetLine }[]; first_ms: number | null; last_ms: number | null } {
	const host = row.host.toLowerCase();
	const calls = parts
		.flatMap((p) => p.records.flatMap((r) => {
			if (row.sandbox && r.sandbox !== row.sandbox) return [];
			const line = netLine(r);
			if (!line || (host && line.host.toLowerCase() !== host)) return [];
			return [{ at_ms: r.at_ms, line }];
		}))
		.sort((a, b) => b.at_ms - a.at_ms);
	return { calls, first_ms: calls.at(-1)?.at_ms ?? null, last_ms: calls[0]?.at_ms ?? null };
}

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** The last hour in words; `blocked` and `lost` only when there are some. */
export function netSummary(parts: NetPart[], nowMs = Date.now()): { calls: string; blocked?: string; lost?: string } {
	const recent = netRows(parts).filter((r) => r.at_ms > nowMs - HOUR_MS);
	const hosts = new Set(recent.map((r) => r.line.host.toLowerCase()).filter(Boolean)).size;
	const blocked = recent.filter((r) => r.line.blocked).length;
	const lost = parts.reduce((n, p) => n + p.lost, 0);
	return {
		calls: recent.length ? `${count(recent.length, "call", "calls")} to ${count(hosts, "host", "hosts")} in the last hour` : "No calls in the last hour",
		...(blocked ? { blocked: `${blocked} blocked` } : {}),
		...(lost ? { lost: `${count(lost, "record", "records")} could not be written` } : {}),
	};
}

export interface HostRow {
	host: string;
	requests: number;
	conns: number;
	dns: number;
	blocked: number;
	bytes: string;
	credentials: string;
}

type Counts = { requests: number; conns: number; dns: number; blocked: number };
const calls = (h: Counts) => h.requests + h.conns + h.dns + h.blocked;

/** Each hour's counts added up per host, the busiest first. */
export function hostRows(parts: NetPart[]): HostRow[] {
	const by = new Map<string, { host: string; requests: number; conns: number; dns: number; blocked: number; bytes: number; creds: Set<string> }>();
	for (const r of parts.flatMap((p) => p.rows)) {
		let h = by.get(r.host);
		if (!h) by.set(r.host, (h = { host: r.host, requests: 0, conns: 0, dns: 0, blocked: 0, bytes: 0, creds: new Set() }));
		h.requests += r.requests;
		h.conns += r.conns;
		h.dns += r.dns;
		h.blocked += r.blocked;
		h.bytes += r.up + r.down;
		for (const c of r.credentials ?? []) h.creds.add(c);
	}
	return [...by.values()]
		.sort((a, b) => calls(b) - calls(a) || a.host.localeCompare(b.host))
		.map(({ creds, bytes, ...h }) => ({ ...h, bytes: sizeText(bytes), credentials: [...creds].join(", ") }));
}

export interface FleetRow extends Counts {
	machine: string;
	sandbox: string;
	host: string;
	/** Bytes sent and received. */
	up: number;
	down: number;
	credentials: string[];
}

const busiest = (a: FleetRow, b: FleetRow) => calls(b) - calls(a) || a.host.localeCompare(b.host) || a.machine.localeCompare(b.machine) || a.sandbox.localeCompare(b.sandbox);

/** Every machine's hourly counts added up per machine, sandbox and host, the busiest first. */
export function fleetRows(parts: NetPart[]): FleetRow[] {
	const by = new Map<string, Counts & { machine: string; sandbox: string; host: string; up: number; down: number; creds: Set<string> }>();
	for (const p of parts)
		for (const r of p.rows) {
			const key = JSON.stringify([p.machine, r.sandbox, r.host]);
			let h = by.get(key);
			if (!h) by.set(key, (h = { machine: p.machine, sandbox: r.sandbox, host: r.host, requests: 0, conns: 0, dns: 0, blocked: 0, up: 0, down: 0, creds: new Set() }));
			h.requests += r.requests;
			h.conns += r.conns;
			h.dns += r.dns;
			h.blocked += r.blocked;
			h.up += r.up;
			h.down += r.down;
			for (const c of r.credentials ?? []) h.creds.add(c);
		}
	return [...by.values()].map(({ creds, ...h }) => ({ ...h, credentials: [...creds] })).sort(busiest);
}

export interface FleetFilter {
	/** Words that must all appear in the host, sandbox, machine or a credential's name. */
	q?: string;
	/** Only these machines; all when empty or absent. */
	machines?: string[];
	creds?: "any" | "with" | "without";
	/** Only rows with a refused call. */
	blocked?: boolean;
}

/** The rows the filter keeps. `about` adds words the app knows about a row (its sandbox's repository and agent). */
export function filterFleet(rows: FleetRow[], f: FleetFilter, about: (r: FleetRow) => string = () => ""): FleetRow[] {
	const words = (f.q ?? "").toLowerCase().split(/\s+/).filter(Boolean);
	return rows.filter((r) => {
		if (f.machines?.length && !f.machines.includes(r.machine)) return false;
		if (f.creds === "with" && !r.credentials.length) return false;
		if (f.creds === "without" && r.credentials.length) return false;
		if (f.blocked && !r.blocked) return false;
		if (!words.length) return true;
		const text = [r.host, r.sandbox, r.machine, ...r.credentials, about(r)].join(" ").toLowerCase();
		return words.every((w) => text.includes(w));
	});
}

export type FleetKey = "machine" | "sandbox" | "host" | "requests" | "conns" | "dns" | "blocked" | "up" | "down" | "credentials";

/** The rows ordered by one column, numbers as numbers, ties busiest first; a new array. */
export function sortFleet<T extends FleetRow>(rows: T[], key: FleetKey, dir: "asc" | "desc"): T[] {
	const sign = dir === "asc" ? 1 : -1;
	const value = (r: T) => (key === "credentials" ? r.credentials.join(", ") : r[key]);
	return [...rows].sort((a, b) => {
		const x = value(a);
		const y = value(b);
		const c = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y));
		return c * sign || busiest(a, b);
	});
}

export interface FleetGroup extends FleetRow {
	/** How many sandboxes and hosts the group covers. */
	sandboxes: number;
	hosts: number;
}

/** The rows added up per host or per sandbox ("pair" keeps each sandbox and host apart); where a group covers more than one machine, sandbox or host, that field is "". */
export function groupFleet(rows: FleetRow[], by: "pair" | "host" | "sandbox"): FleetGroup[] {
	if (by === "pair") return rows.map((r) => ({ ...r, sandboxes: 1, hosts: 1 }));
	const groups = new Map<string, FleetRow[]>();
	for (const r of rows) {
		const key = by === "host" ? r.host : JSON.stringify([r.machine, r.sandbox]);
		groups.set(key, [...(groups.get(key) ?? []), r]);
	}
	const one = (vals: string[]) => (new Set(vals).size === 1 ? vals[0] : "");
	return [...groups.values()]
		.map((rs) => {
			const t = fleetTotals(rs);
			return {
				machine: one(rs.map((r) => r.machine)),
				sandbox: one(rs.map((r) => r.sandbox)),
				host: one(rs.map((r) => r.host)),
				requests: t.requests,
				conns: t.conns,
				dns: t.dns,
				blocked: t.blocked,
				up: t.up,
				down: t.down,
				credentials: [...new Set(rs.flatMap((r) => r.credentials))],
				sandboxes: t.sandboxes,
				hosts: t.hosts,
			};
		})
		.sort(busiest);
}

/** Every count and byte of the rows, and how many sandboxes and hosts they cover. */
export function fleetTotals(rows: FleetRow[]): Counts & { up: number; down: number; sandboxes: number; hosts: number } {
	const t = { requests: 0, conns: 0, dns: 0, blocked: 0, up: 0, down: 0 };
	for (const r of rows) {
		t.requests += r.requests;
		t.conns += r.conns;
		t.dns += r.dns;
		t.blocked += r.blocked;
		t.up += r.up;
		t.down += r.down;
	}
	return { ...t, sandboxes: new Set(rows.map((r) => `${r.machine}/${r.sandbox}`)).size, hosts: new Set(rows.map((r) => r.host)).size };
}

/** The rows as CSV, raw byte counts; `sandboxName` names a sandbox as the table shows it. */
export function fleetCsv(rows: FleetRow[], sandboxName: (r: FleetRow) => string = (r) => r.sandbox): string {
	const cell = (v: string | number) => {
		const s = String(v);
		return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
	};
	const head = "machine,sandbox,host,requests,connections,dns,blocked,bytes_up,bytes_down,credentials";
	return [head, ...rows.map((r) => [r.machine, sandboxName(r), r.host, r.requests, r.conns, r.dns, r.blocked, r.up, r.down, r.credentials.join(" ")].map(cell).join(","))].join("\n") + "\n";
}

/** The rows whose host holds `q`, in any case; all of them when `q` is blank. */
export function matchHost<T extends { host: string }>(rows: T[], q: string): T[] {
	const want = q.trim().toLowerCase();
	return want ? rows.filter((r) => r.host.toLowerCase().includes(want)) : rows;
}

export interface FleetBlock {
	at_ms: number;
	machine: string;
	sandbox: string;
	host: string;
	dest: string;
	detail: string;
}

/** Every machine's refusals, newest first. */
export function fleetBlocked(parts: NetPart[]): FleetBlock[] {
	return parts
		.flatMap((p) =>
			p.records.flatMap((r) => {
				const line = r.kind === "blocked" ? netLine(r) : null;
				return line ? [{ at_ms: r.at_ms, machine: p.machine, sandbox: r.sandbox, host: line.host, dest: line.dest, detail: line.detail }] : [];
			}),
		)
		.sort((a, b) => b.at_ms - a.at_ms);
}

/** What to say under the table: each machine that did not answer, then each that lost records. */
export function fleetNotes(parts: NetPart[]): { machine: string; text: string }[] {
	return [
		...parts.filter((p) => p.error).map((p) => ({ machine: p.machine, text: `${p.machine} did not answer: ${p.error}` })),
		...parts.filter((p) => !p.error && p.lost > 0).map((p) => ({ machine: p.machine, text: `${p.machine}: ${count(p.lost, "record", "records")} could not be written` })),
	];
}
