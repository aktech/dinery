// The git identity agents commit as, in the words `dine profile show` uses,
// read from each machine's copy of the agent profile.

import type { Profile, Role } from "./types";

const OWN = "each machine's own git identity";

/** The fleet-wide identity, exactly as `dine profile show` prints it after "git: ". */
export function identityLine(p: Profile): string {
	return p.git_name && p.git_email ? `${p.git_name} <${p.git_email}>` : OWN;
}

/** The identity of the first machine read, and every machine's own when they do not agree. */
export function fleetIdentity(read: { machine: string; profile: Profile }[]): { line: string; differs: { machine: string; line: string }[] | null } {
	const lines = read.map((r) => ({ machine: r.machine, line: identityLine(r.profile) }));
	const differs = new Set(lines.map((l) => l.line)).size > 1 ? lines : null;
	return { line: lines[0]?.line ?? OWN, differs };
}

/**
 * What agents the signed-in person starts commit as, when that is not the
 * fleet-wide identity (null when it is). Mirrors `Profile::identity_for`:
 * their own identity first, the fleet's for an owner (and a device, which
 * names no one), none for anyone else. `me` is the machine's answer to `me`.
 */
export function yourAgentsIdentity(p: Profile, me: { email: string | null; role: Role }): string | null {
	if (!me.email) return null;
	const own = p.identities?.[me.email];
	if (own) return `${own.name} <${own.email}>`;
	return me.role === "owner" ? null : "no git identity";
}
