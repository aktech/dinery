// A sandbox's credentials switched on the agent page, applied together: a
// sandbox takes its credentials when it boots, so one restart covers them all.

import type { PolicyChange } from "./types.ts";

/** What turns the sandbox's `current` credentials into `wanted`: revokes first, then grants. */
export function grantChanges(current: string[], wanted: Set<string>): PolicyChange[] {
	return [
		...current.filter((c) => !wanted.has(c)).map((credential): PolicyChange => ({ change: "revoke", credential })),
		...[...wanted].filter((c) => !current.includes(c)).map((credential): PolicyChange => ({ change: "grant", credential })),
	];
}

/** Whether credential `c` may go to a sandbox of `owner` (absent: no one person's, such as one the CLI started): a
 * person's own credential (its id carries their private prefix, so it differs from its name) only to a person's. */
export function lendable(c: { name: string; id?: string }, owner: string | undefined): boolean {
	return owner !== undefined || !c.id || c.id === c.name;
}
