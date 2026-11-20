// Bare agents (dine_proto::bare): a sandbox that gets none of the owner's
// agent profile and only what is chosen for it, and whose output is
// untrusted. Its presence on a sandbox, workflow or schedule target is what
// makes it bare; an empty object is bare without notifications.

import type { Network } from "./types";

/** What a bare sandbox was granted beyond the strict defaults. */
export interface Bare {
	/** Its agents may send the owner notifications with `dine notify`. */
	notify?: boolean;
}

/** True when `x` (a sandbox, a workflow, a schedule target) is bare. */
export function isBare(x: { bare?: Bare | null } | null | undefined): boolean {
	return x?.bare != null;
}

/** New agent's Profile choice: the owner's full agent profile, or bare. */
export type Profile = "full" | "bare";

/** The grant a Profile choice sends: none for Full. */
export function bareOf(profile: Profile, notify: boolean): Bare | undefined {
	return profile === "bare" ? (notify ? { notify: true } : {}) : undefined;
}

/** Reaches nothing at all (dine_proto::Network::none). */
export const NO_NETWORK: Network = { allowlist: true, allow: [], deny: [] };

/** The network a start shows and gets: a bare one reaches nothing unless one was picked on the form. */
export function startNetwork(profile: Profile, network: Network, picked: boolean): Network {
	return profile === "bare" && !picked ? NO_NETWORK : network;
}

/** What a start sends of the form's grants. A bare one never starts other agents (the machine refuses it). */
export function startGrants(f: { profile: Profile; notify: boolean; credentials: string[]; network: Network; networkPicked: boolean; delegate: number }): { credentials: string[]; network: Network; delegate: number; bare?: Bare } {
	const bare = bareOf(f.profile, f.notify);
	const out = { credentials: f.credentials, network: startNetwork(f.profile, f.network, f.networkPicked), delegate: bare ? 0 : f.delegate };
	return bare ? { ...out, bare } : out;
}

/** The credentials that start switched off: for a bare start every one (the agent's own sign-in stays on), else `off`. */
export function accessOff(profile: Profile, creds: { name: string }[], off: Set<string>): Set<string> {
	return profile === "bare" ? new Set(creds.map((c) => c.name)) : off;
}
