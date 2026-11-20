// What the Credentials page says about databases: where each one is and how
// it is guarded, the request that adds one (its password sent once), and a
// test's report in the words `dine db test` prints.

import { parseTags } from "./cred-tags.ts";
import type { DbInfo, DbTest, Request } from "./types.ts";

/** `user@host:port/database`. */
export function dbTarget(d: DbInfo): string {
	return `${d.user}@${d.host}:${d.port}/${d.database}`;
}

/** The variable a granted sandbox finds it in, named as dined names it (`DATABASE_URL` too when it is the only one). */
export function dbVar(name: string): string {
	return `DATABASE_URL_${name.replace(/[^A-Za-z0-9]/g, "_").toUpperCase()}`;
}

/** Its sslmode, and the name its certificate is checked against when not the host. */
export function dbTls(d: DbInfo): string {
	return d.sslmode === "verify-full" && d.tls_name ? `verify-full as ${d.tls_name}` : d.sslmode;
}

/** What its TLS checks, in words. */
export function dbTlsWords(d: DbInfo): string {
	if (d.sslmode === "disable") return "Not encrypted: plain TCP, on a private address only";
	if (d.sslmode === "require") return "Encrypted, the certificate not checked";
	return `Encrypted, the certificate checked against ${d.ca ? "its own CA" : "the public web roots"} and the name ${d.tls_name ?? d.host}`;
}

/** How long a statement may run, as `dine db ls` says it. */
export function dbTimeout(ms: number): string {
	return `stops after ${Math.ceil(ms / 1000)} s`;
}

/** The row's line: where it is, its network, its TLS, and its timeout when set. */
export function dbLine(d: DbInfo): string {
	return [dbTarget(d), d.network, dbTls(d), d.statement_timeout_ms ? dbTimeout(d.statement_timeout_ms) : null].filter(Boolean).join(" · ");
}

/** A test's report, word for word as `DbTest::words` in dine_proto. */
export function dbTestWords(t: DbTest): string {
	const s = `Logged in as ${t.user} on ${t.server}. `;
	if (!(t.superuser || t.writable_tables > 0 || t.can_create)) return `${s}This role can only read.`;
	const what = [t.superuser && "it is a superuser", t.writable_tables > 0 && `it can change ${t.writable_tables} table${t.writable_tables === 1 ? "" : "s"}`, t.can_create && "it can create objects"].filter(Boolean);
	return `${s}This role can write (${what.join(", ")}). dine's read-only guard is a second layer, not a substitute: give agents a read-only role, for example: CREATE ROLE agents LOGIN PASSWORD '...'; GRANT pg_read_all_data TO agents;`;
}

const DAY_S = 86_400;

/** A statement timeout typed in seconds; empty is none. */
export function parseTimeout(text: string): { ms?: number; problem?: string } {
	const t = text.trim();
	if (!t) return {};
	if (!/^\d+$/.test(t)) return { problem: `${t} is not whole seconds` };
	const s = Number(t);
	if (s === 0) return { problem: "A statement timeout of 0 s stops everything: leave it empty for none" };
	if (s > DAY_S) return { problem: "A statement timeout can be at most a day (86400 s)" };
	return { ms: s * 1000 };
}

export type DbEngine = "postgres" | "mysql";
export type SslMode = "verify-full" | "require" | "disable";

export interface DbForm {
	name: string;
	engine: DbEngine;
	host: string;
	/** Empty: 5432. */
	port: string;
	database: string;
	user: string;
	password: string;
	network: string;
	sslmode: SslMode;
	tlsName: string;
	/** A CA's PEM; empty: the public web roots. */
	ca: string;
	readOnly: boolean;
	/** Seconds; empty: none. */
	timeout: string;
	tags: string;
}

/** The request that stores the database, or why it cannot be sent yet. The machine checks the rest. */
export function dbAddRequest(f: DbForm): { request?: Extract<Request, { op: "db_add" }>; problem?: string } {
	if (f.engine !== "postgres") return { problem: "MySQL is not supported yet: dine's database proxy speaks Postgres only" };
	const name = f.name.trim().toLowerCase();
	if (!name) return { problem: "Name it" };
	const host = f.host.trim();
	if (!host) return { problem: "Give the host the machine connects to" };
	const p = f.port.trim();
	const port = p ? Number(p) : 5432;
	if (!/^\d*$/.test(p) || port < 1 || port > 65535) return { problem: `${p} is not a port: 1 to 65535` };
	const database = f.database.trim();
	if (!database) return { problem: "Give the database's name" };
	const user = f.user.trim();
	if (!user) return { problem: "Give the role agents log in as" };
	const network = f.network.trim().toLowerCase();
	if (!network) return { problem: "Give the network it is reached from" };
	if (!f.password) return { problem: "Give the role's password" };
	const timeout = parseTimeout(f.timeout);
	if (timeout.problem) return { problem: timeout.problem };
	// Only verify-full checks a certificate's name and CA.
	const checks = f.sslmode === "verify-full";
	const tls_name = checks ? f.tlsName.trim() : "";
	const ca = checks && f.ca.trim() ? f.ca : "";
	return {
		request: {
			op: "db_add",
			name,
			engine: f.engine,
			host,
			port,
			database,
			user,
			password: f.password,
			network,
			sslmode: f.sslmode,
			...(tls_name ? { tls_name } : {}),
			...(ca ? { ca } : {}),
			read_only: f.readOnly,
			...(timeout.ms ? { statement_timeout_ms: timeout.ms } : {}),
			tags: parseTags(f.tags),
		},
	};
}

/** A machine and the private networks it is on; null until it has said. */
export interface MachineNets {
	id: string;
	name: string;
	networks: string[] | null;
}

/** Every network a machine of the fleet is on, once, by name. */
export function knownNetworks(ms: MachineNets[]): string[] {
	return [...new Set(ms.flatMap((m) => m.networks ?? []))].sort();
}

/** The machines a test can run from: those on `network` first (`here` first among them), then those not known yet, then the rest. */
export function dbTestMachines(network: string, ms: MachineNets[], here: string): { id: string; name: string; on: boolean; detail: string }[] {
	const rank = (m: MachineNets) => (m.networks === null ? 1 : m.networks.includes(network) ? 0 : 2);
	return [...ms]
		.sort((a, b) => rank(a) - rank(b) || Number(b.id === here) - Number(a.id === here) || a.name.localeCompare(b.name))
		.map((m) => {
			const on = !!m.networks?.includes(network);
			return { id: m.id, name: m.name, on, detail: m.networks === null ? "Its networks are not known yet" : on ? `On ${network}` : `Not on ${network}` };
		});
}
