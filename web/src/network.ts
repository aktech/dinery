// Which hosts a sandbox can reach, as the Network section edits it: one of
// four choices plus a list of hosts. The same model as `dine new --net
// open|dev|only|none --allow HOST --deny HOST` (net-cases.json holds the
// cases both sides agree on), and as `dine net` stores it.

import presets from "./net-presets.json" with { type: "json" };
import type { Network, Profile } from "./types";

export type NetPreset = "open" | "dev" | "only" | "none";

/** The section's state: the choice, and the hosts typed for it. Hosts a choice does not use are kept, not sent. */
export interface NetForm {
	preset: NetPreset;
	/** Open: also reachable (an address on the home network). Dev and only: the list. */
	allow: string[];
	/** Open only: blocked. */
	deny: string[];
}

/** Package registries, GitHub and model APIs: `dine new --net dev`. */
export const DEV_HOSTS: string[] = presets.dev;

export const OPEN: Network = { allowlist: false, allow: [], deny: [] };

export function networkOf(f: NetForm): Network {
	switch (f.preset) {
		case "open":
			return { allowlist: false, allow: [...f.allow], deny: [...f.deny] };
		case "dev":
			return { allowlist: true, allow: [...DEV_HOSTS, ...f.allow.filter((h) => !DEV_HOSTS.includes(h))], deny: [] };
		case "only":
			return { allowlist: true, allow: [...f.allow], deny: [] };
		case "none":
			return { allowlist: true, allow: [], deny: [] };
	}
}

/** The choice that makes `n`: an allowlist holding every dev host is the dev choice plus the rest. */
export function formOf(n: Network): NetForm {
	if (!n.allowlist) return { preset: "open", allow: [...n.allow], deny: [...n.deny] };
	if (n.allow.length === 0) return { preset: "none", allow: [], deny: [] };
	if (DEV_HOSTS.every((h) => n.allow.includes(h))) return { preset: "dev", allow: n.allow.filter((h) => !DEV_HOSTS.includes(h)), deny: [] };
	return { preset: "only", allow: [...n.allow], deny: [] };
}

/** The default a new sandbox gets: the starter's own, else the owner's, else the public internet (`Profile::network_for`). */
export function defaultNetwork(profile: Pick<Profile, "networks"> | null, who: string | null): Network {
	const n = profile?.networks ?? {};
	return (who ? n[who] : undefined) ?? n.owner ?? OPEN;
}

const IPV4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/;

function isIpv6(h: string): boolean {
	if (!h.includes(":") || /[^0-9a-f:.]/.test(h)) return false;
	try {
		new URL(`http://[${h}]/`);
		return true;
	} catch {
		return false;
	}
}

const isIp = (h: string) => IPV4.test(h) || isIpv6(h);

/** A DNS name of two labels or more, optionally `*.` in front (`policy::valid_domain`). */
function validDomain(h: string): boolean {
	const name = h.startsWith("*.") ? h.slice(2) : h;
	const labels = name.split(".");
	const label = (l: string) => l.length > 0 && l.length <= 63 && !l.startsWith("-") && !l.endsWith("-") && /^[a-z0-9-]+$/.test(l);
	return name.length <= 253 && labels.length >= 2 && labels.every(label) && !/^\d+$/.test(labels[labels.length - 1]);
}

/** A host dined takes (`policy::host`): a name, *.suffix, IP address or CIDR range, any case. */
export function validHost(raw: string): boolean {
	const h = raw.trim().toLowerCase();
	const slash = h.indexOf("/");
	if (slash >= 0) {
		const [ip, bits] = [h.slice(0, slash), h.slice(slash + 1)];
		const max = IPV4.test(ip) ? 32 : isIpv6(ip) ? 128 : -1;
		return max > 0 && /^\d{1,3}$/.test(bits) && Number(bits) <= max;
	}
	return isIp(h) || validDomain(h);
}

/** Why `raw` cannot be added to the form's list, in a sentence; null when it can. */
export function hostProblem(raw: string, f: NetForm, list: "allow" | "deny" = "allow"): string | null {
	const h = raw.trim().toLowerCase();
	if (/^[a-z]+:\/\//.test(h)) return "Type the host without https:// or a path, like example.com.";
	if (/^[^/\[\]]+:\d+$/.test(h)) return "Type the host without a port: every port of it is reachable.";
	if (!validHost(h)) return `${h || "That"} is not a host. Use a name like example.com, *.example.com for its subdomains, or an address like 10.0.0.20 or 10.0.0.0/24.`;
	if (f[list].includes(h)) return `${h} is in the list already.`;
	if (list === "allow" && f.preset === "dev" && DEV_HOSTS.includes(h)) return `${h} is one of the dev hosts already.`;
	return null;
}

/** Hosts after the first few, counted. */
function some(hosts: string[], max = 4): string {
	return hosts.length <= max ? hosts.join(", ") : `${hosts.slice(0, max).join(", ")} and ${hosts.length - max} more`;
}

/** What the sandbox can reach, in a sentence. `credHosts`: where its credentials go, which are always reachable. */
export function reachSentence(n: Network, credHosts: string[]): string {
	if (!n.allowlist) {
		const except = n.deny.length ? ` except ${some(n.deny)}` : "";
		const plus = n.allow.length ? `, plus ${some(n.allow)}` : "";
		const lan = n.allow.some((h) => isIp(h.split("/")[0]));
		return `The public internet${except}${plus}. Never this machine or ${lan ? "the rest of " : ""}your home network.`;
	}
	const extra = credHosts.filter((h) => !n.allow.includes(h));
	if (n.allow.length === 0) return extra.length ? `Nothing but ${some(extra)}, for its credentials.` : "Nothing. Not even package registries or model APIs.";
	const listed = DEV_HOSTS.every((h) => n.allow.includes(h)) ? ["common dev hosts", ...n.allow.filter((h) => !DEV_HOSTS.includes(h))] : n.allow;
	return `Only ${some(listed)}${extra.length ? `, and ${some(extra)} for its credentials` : ""}.`;
}

/** The network in a few words, for the boot screen. */
export function netLabel(n: Network): string {
	const f = formOf(n);
	const more = f.allow.length ? ` plus ${f.allow.length} host${f.allow.length === 1 ? "" : "s"}` : "";
	switch (f.preset) {
		case "open":
			return `Public internet${f.deny.length ? `, ${f.deny.length} blocked` : ""}${more}`;
		case "dev":
			return `Common dev hosts${more}`;
		case "only":
			return `Only ${f.allow.length} host${f.allow.length === 1 ? "" : "s"}`;
		case "none":
			return "No network";
	}
}
