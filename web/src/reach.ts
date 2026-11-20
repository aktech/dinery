// Which machines reach a credential: one whose service is on a home network
// (a built-in token connector marked `lan`, or a host any machine
// lists among its LAN hosts) works only in sandboxes on a machine that lists
// it. A database credential works only on a machine on its network
// (`MachineSettings.networks`). The machine refuses the rest
// (`policy::unreachable`, `policy::off_network`); this says so before Start,
// with the machines that would work.

import catalogue from "../../crates/dine-proto/src/connectors.json" with { type: "json" };

interface Provider {
	id: string;
	name: string;
	hosts?: string[];
	lan?: boolean;
}
const cat = catalogue as { providers: Provider[]; token_providers: Provider[] };
const lanConnectorHosts = cat.token_providers.filter((p) => p.lan).flatMap((p) => p.hosts ?? []);

/** A machine, its LAN hosts and the names of its networks; each null until it answers. */
export interface MachineReach {
	id: string;
	name: string;
	lan: string[] | null;
	networks: string[] | null;
}

export interface ReachCred {
	name: string;
	hosts: string[];
	connection?: { provider: string } | null;
	db?: { network: string } | null;
}

const has = (list: string[], h: string) => list.some((x) => x.toLowerCase() === h.toLowerCase());

/** What a person calls `c`: its connector's name, else its own. */
function serviceName(c: ReachCred): string {
	const id = c.connection?.provider;
	return [...cat.token_providers, ...cat.providers].find((p) => p.id === id)?.name ?? c.name;
}

/**
 * Why `creds` would not work on machine `chosen`: the first credential with
 * a host on a home network `chosen` does not list, or a database on a
 * network `chosen` is not on, and the machines that would work. Null when
 * every one is reachable there, or `chosen` has not said.
 */
export function reachProblem(creds: ReachCred[], chosen: string, machines: MachineReach[]): { text: string; machines: string[] } | null {
	const me = machines.find((m) => m.id === chosen);
	const here = me?.lan;
	if (!here || !me.networks) return null;
	const lists = machines.flatMap((m) => (m.lan ? [m.lan] : []));
	for (const c of creds) {
		const net = c.db?.network;
		if (net && !me.networks.includes(net)) {
			const on = machines.filter((m) => m.networks?.includes(net));
			if (!on.length) return { text: `${c.name} lives on network ${net}. No machine of the fleet is on network ${net}: join one and add it in Settings > Machines.`, machines: [] };
			return { text: `${c.name} lives on network ${net}, which only ${on.map((m) => m.name).join(" or ")} is on.`, machines: on.map((m) => m.id) };
		}
		const missing = c.hosts.filter((h) => (has(lanConnectorHosts, h) || lists.some((l) => has(l, h))) && !has(here, h));
		if (!missing.length) continue;
		const what = serviceName(c);
		const from = machines.filter((m) => m.lan && missing.every((h) => has(m.lan!, h)));
		if (!from.length) return { text: `${what} is on a home network no machine lists among its LAN hosts (${missing.join(", ")}).`, machines: [] };
		return { text: `${what} is reachable only from ${from.map((m) => m.name).join(" or ")}.`, machines: from.map((m) => m.id) };
	}
	return null;
}

/** `reachProblem` for a machine field's value: for "any", the first machine where `creds` would not work. */
export function reachFor(creds: ReachCred[], machine: string, machines: MachineReach[]): { text: string; machines: string[] } | null {
	if (machine !== "any") return reachProblem(creds, machine, machines);
	for (const m of machines) {
		const p = reachProblem(creds, m.id, machines);
		if (p) return p;
	}
	return null;
}

/** What Start says for `p`: move to a machine that works when there is one, else leave the credential out. */
export function reachBlocker(p: { text: string; machines: string[] } | null): string | null {
	if (!p) return null;
	return `${p.text} ${p.machines.length ? "Start it there, or leave it out." : "Or leave it out."}`;
}
