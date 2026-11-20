// What one Save of the git identity card sends: the fleet's identity when an owner changed it, and the person's
// own identity set when switched on and filled in, or removed when switched off. Ready only when it all can go.

import type { ProfileChange } from "./types.ts";

type Identity = { name: string; email: string };

export function identityChanges(
	now: { fleet: Identity; own: Identity | null; user: string | null; mayEditFleet: boolean },
	form: { name: string; email: string; ownOn: boolean; ownName: string; ownEmail: string },
): { changes: ProfileChange[]; ready: boolean } {
	const changes: ProfileChange[] = [];
	let ready = true;
	const name = form.name.trim();
	const email = form.email.trim();
	if (now.mayEditFleet && (name !== now.fleet.name || email !== now.fleet.email)) {
		if (name && email) changes.push({ change: "git", name, email });
		else ready = false;
	}
	if (now.user) {
		const ownName = form.ownName.trim();
		const ownEmail = form.ownEmail.trim();
		if (form.ownOn) {
			if (!ownName || !ownEmail) ready = false;
			else if (ownName !== now.own?.name || ownEmail !== now.own?.email) changes.push({ change: "set_identity", user: now.user, name: ownName, email: ownEmail });
		} else if (now.own) changes.push({ change: "remove_identity", user: now.user });
	}
	return { changes, ready: ready && changes.length > 0 };
}
