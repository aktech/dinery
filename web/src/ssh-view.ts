// What the Credentials page says and sends about SSH keys: the vault name
// made from a label, hosts checked as the machine checks them, host keys to
// pin, and one line per signature the machine made or refused.

import type { Request, SshUse } from "./types.ts";

/** The most hosts one key takes (dine_proto::ssh::MAX_SSH_HOSTS). */
const MAX_HOSTS = 64;

const V4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

/** An IPv6 address written the short way, or null. */
function v6(s: string): string | null {
	if (!s.includes(":")) return null;
	try {
		return new URL(`http://[${s}]/`).hostname.slice(1, -1);
	} catch {
		return null;
	}
}

/** An address as the machine writes it, with whether it is IPv6; null when not one. */
function ip(s: string): { ip: string; six: boolean } | null {
	if (V4.test(s)) return { ip: s, six: false };
	const six = v6(s);
	return six ? { ip: six, six: true } : null;
}

/** A DNS name, `*.` for its subdomains, as dine_proto::valid_domain has it. */
function domain(h: string): boolean {
	const name = h.startsWith("*.") ? h.slice(2) : h;
	const labels = name.split(".");
	const label = (l: string) => /^[a-z0-9-]{1,63}$/.test(l) && !l.startsWith("-") && !l.endsWith("-");
	return name.length <= 253 && labels.length >= 2 && labels.every(label) && !/^\d+$/.test(labels[labels.length - 1]) && !(h.startsWith("*.") && labels.length < 3);
}

interface SshHost {
	user: string | null;
	/** A name, an address or a range, written the machine's way. */
	target: string;
	port: number;
	six: boolean;
	/** One host a login can name: not a range or a wildcard. */
	concrete: boolean;
}

/** One host as `[user@]host[:port]`, written as the machine keeps it, or null when it is not one (dine_proto::ssh::SshHost). */
function sshHost(s: string): string | null {
	const h = parseHost(s);
	return h && `${h.user ? `${h.user}@` : ""}${h.six && h.port !== 22 ? `[${h.target}]` : h.target}${h.port === 22 ? "" : `:${h.port}`}`;
}

function parseHost(s: string): SshHost | null {
	const t = s.trim();
	const at = t.indexOf("@");
	let user: string | null = null;
	let rest = t;
	if (at >= 0) {
		user = t.slice(0, at);
		rest = t.slice(at + 1);
		if (!/^[A-Za-z0-9._-]{1,32}$/.test(user) || user.startsWith("-")) return null;
	}
	let host: string;
	let port: string | null = null;
	if (rest.startsWith("[")) {
		const end = rest.indexOf("]");
		if (end < 0) return null;
		host = rest.slice(1, end);
		const after = rest.slice(end + 1);
		if (after) {
			if (!after.startsWith(":")) return null;
			port = after.slice(1);
		}
	} else if ((rest.match(/:/g) ?? []).length > 1) {
		host = rest;
	} else {
		const c = rest.indexOf(":");
		host = c < 0 ? rest : rest.slice(0, c);
		port = c < 0 ? null : rest.slice(c + 1);
	}
	const n = port === null ? 22 : /^\+?\d+$/.test(port) ? Number(port) : NaN;
	if (!(n >= 1 && n <= 65535)) return null;
	host = host.toLowerCase();
	const slash = host.indexOf("/");
	if (slash >= 0) {
		const a = ip(host.slice(0, slash));
		const bits = host.slice(slash + 1);
		if (!a || !/^\d+$/.test(bits) || Number(bits) > (a.six ? 128 : 32)) return null;
		return { user, target: `${a.ip}/${Number(bits)}`, port: n, six: false, concrete: false };
	}
	const a = ip(host);
	if (a) return { user, target: a.ip, port: n, six: a.six, concrete: true };
	if (domain(host)) return { user, target: host, port: n, six: false, concrete: !host.startsWith("*.") };
	return null;
}

/** Hosts typed as a list (commas, spaces or lines), each checked and kept once, in order; or the first that is not one. */
export function parseSshHosts(text: string): { hosts: string[]; problem?: string } {
	const hosts: string[] = [];
	for (const s of text.split(/[\s,]+/).filter(Boolean)) {
		const h = sshHost(s);
		if (!h) return { hosts, problem: `${s} is not an SSH host: use [user@]host[:port], the host a name such as lab.example.com, an address or a range such as 10.0.0.0/24` };
		if (!hosts.includes(h)) hosts.push(h);
	}
	if (hosts.length > MAX_HOSTS) return { hosts, problem: `An SSH key takes at most ${MAX_HOSTS} hosts` };
	return { hosts };
}

/** The most characters a key's vault name has. */
const MAX_NAME = 40;

/** A vault name for a key labelled `label`: lowercase a-z, 0-9 and -, at most 40, none of `taken`. */
export function sshKeyName(label: string, taken: string[]): string {
	const base =
		label
			.toLowerCase()
			.replace(/[^a-z0-9]+/g, "-")
			.replace(/^-+|-+$/g, "")
			.slice(0, MAX_NAME)
			.replace(/-+$/, "") || "ssh-key";
	if (!taken.includes(base)) return base;
	for (let i = 2; ; i++) {
		const end = `-${i}`;
		const n = `${base.slice(0, MAX_NAME - end.length).replace(/-+$/, "")}${end}`;
		if (!taken.includes(n)) return n;
	}
}

export interface SshForm {
	label: string;
	hosts: string;
	/** An OpenSSH private key file's text; empty: the machine makes a new key. */
	privateKey: string;
	passphrase: string;
}

/** The request that stores the key, named from its label against `taken`, or why it cannot be sent yet. */
export function sshAddRequest(f: SshForm, taken: string[]): { request?: Extract<Request, { op: "ssh_key_add" }>; problem?: string } {
	const label = f.label.trim();
	if (!label) return { problem: "Give it a label, such as Lab server" };
	const file = f.privateKey.trim();
	if (file && !/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(file))
		return { problem: /^(ssh-|ecdsa-|sk-)/.test(file) ? "That is a public key: paste the private key file (it starts with -----BEGIN)" : "Paste an OpenSSH private key file (it starts with -----BEGIN)" };
	const h = parseSshHosts(f.hosts);
	if (h.problem) return { problem: h.problem };
	return {
		request: {
			op: "ssh_key_add",
			name: sshKeyName(label, taken),
			label,
			...(file ? { private_key: f.privateKey } : {}),
			...(file && f.passphrase ? { passphrase: f.passphrase } : {}),
			hosts: h.hosts,
		},
	};
}

const KEY_TYPE = /^(ssh-[a-z0-9-]+|ecdsa-sha2-[a-z0-9-]+|sk-[a-z0-9@.-]+|rsa-sha2-[0-9]+)$/;
const BASE64 = /^[A-Za-z0-9+/]{16,}={0,2}$/;

/**
 * The request that pins host keys for key `name`: `host` as host[:port],
 * and `text` known_hosts or ssh-keyscan lines (`[host:port] type base64`).
 * With `host` empty, the host the lines name.
 */
export function sshPinRequest(name: string, host: string, text: string): { request?: Extract<Request, { op: "ssh_key_pin" }>; problem?: string } {
	const keys: string[] = [];
	let named = "";
	for (const line of text.split("\n")) {
		const t = line.trim().split(/\s+/);
		if (t[0]?.startsWith("#")) continue;
		const i = t.findIndex((w, j) => KEY_TYPE.test(w) && BASE64.test(t[j + 1] ?? ""));
		if (i < 0) continue;
		const key = `${t[i]} ${t[i + 1]}`;
		if (!keys.includes(key)) keys.push(key);
		if (i > 0 && !named) named = t[0].split(",")[0];
	}
	if (!keys.length) return { problem: "Paste the host's key: a line such as ssh-ed25519 AAAA..." };
	const given = host.trim() || named;
	if (!given) return { problem: "Name the host this key is for" };
	const h = parseHost(given.includes("@") ? given.slice(given.indexOf("@") + 1) : given);
	if (!h) return { problem: `${given} is not a host name or address` };
	if (!h.concrete) return { problem: `${given} is a range: pin a key for one host` };
	return { request: { op: "ssh_key_pin", name, host: h.target, port: h.port, keys } };
}

/** A key line as its type and last characters: `ssh-ed25519 …h2l9GKJl`. */
export function shortKey(key: string): string {
	const [type, data = ""] = key.trim().split(/\s+/);
	return data.length > 8 ? `${type} …${data.slice(-8)}` : key.trim();
}

/** Where a signature was for: `user@host[:port]`. */
export function sshUseTarget(u: SshUse): string {
	if (!u.host) return "an unnamed host";
	const host = u.host.includes(":") && u.port && u.port !== 22 ? `[${u.host}]` : u.host;
	return `${u.user ? `${u.user}@` : ""}${host}${u.port && u.port !== 22 ? `:${u.port}` : ""}`;
}

/** Whether the machine refused a key file for want of its passphrase. */
export function needsPassphrase(message: string): boolean {
	return message.includes("protected by a passphrase");
}
