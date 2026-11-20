// The credentials an agent starts with, as its boot screen lists them: by
// provider, one row each, named the way the Credentials page names them.

import { providerGroups } from "./cred-groups.ts";
import { credLabel } from "./cred-identity.ts";
import type { CredInfo } from "./types.ts";

export interface AccessRow {
	key: string;
	/** The account, else its owner's name for it. */
	name: string;
	tags: string[];
	/** Null for a reference no stored credential matches. */
	cred: CredInfo | null;
}

export interface AccessGroup {
	key: string;
	label: string;
	rows: AccessRow[];
}

/** Granted credentials by provider, in the Credentials page's order; references no credential matches last, as "Not found". */
export function accessGroups(granted: (CredInfo | string)[]): AccessGroup[] {
	const known = granted.filter((c): c is CredInfo => typeof c !== "string");
	const missing = granted.filter((c): c is string => typeof c === "string");
	const groups: AccessGroup[] = providerGroups(known).map((g) => ({
		key: g.key,
		label: g.label,
		rows: g.creds.map((c) => ({ key: c.id || c.name, name: credLabel(c).who, tags: c.tags ?? [], cred: c })),
	}));
	if (missing.length) groups.push({ key: "missing", label: "Not found", rows: missing.map((r) => ({ key: r, name: r, tags: [], cred: null })) });
	return groups;
}
