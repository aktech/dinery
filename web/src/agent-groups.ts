// The agents list grouped by repository: each sandbox's set of repositories is one group, so everything running on a
// repository, or on the same few repositories together, shows in one place with its states counted.

import type { Bucket } from "./route.ts";

export interface Group<T> {
	/** The group's repositories ("owner/name"), sorted; empty for sandboxes with none. */
	repos: string[];
	rows: T[];
	/** Agents per state; shells are not counted. */
	counts: Record<Bucket, number>;
}

/** Rows grouped by their repositories: groups that need you first, then those with agents working, then by name; the group
 * with no repository last. `bucketOf` gives null for a row that is not an agent (a shell). */
export function groupRows<T>(rows: T[], reposOf: (r: T) => string[], bucketOf: (r: T) => Bucket | null): Group<T>[] {
	const by = new Map<string, Group<T>>();
	for (const r of rows) {
		const seen = new Map<string, string>();
		for (const name of reposOf(r)) if (!seen.has(name.toLowerCase())) seen.set(name.toLowerCase(), name);
		const repos = [...seen.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([, name]) => name);
		const key = [...seen.keys()].sort().join("\n");
		const g = by.get(key) ?? { repos, rows: [], counts: { needs: 0, working: 0, idle: 0, stopped: 0 } };
		g.rows.push(r);
		const b = bucketOf(r);
		if (b) g.counts[b]++;
		by.set(key, g);
	}
	return [...by.values()].sort(
		(a, b) =>
			Number(a.repos.length === 0) - Number(b.repos.length === 0) ||
			b.counts.needs - a.counts.needs ||
			b.counts.working - a.counts.working ||
			a.repos.join(" ").toLowerCase().localeCompare(b.repos.join(" ").toLowerCase()),
	);
}
