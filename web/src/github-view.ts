// The GitHub section: every machine's feeds as one list of accounts, and the
// links between pull requests and the agents working on their branches.

import type { Row } from "./model.ts";
import type { GhAccount, GhItem, Head, Reason } from "./types";
import type { GhList } from "./view.ts";

/** An account's feed, with the machine that answered it: requests about its items go there. */
export interface Feed {
	machine: string;
	account: GhAccount;
}

/** Each GitHub account once, in the order machines listed them. The same account
 * stored on several machines comes from the one that asked GitHub last. */
export function mergeFeeds(answers: { machine: string; accounts: GhAccount[] }[]): Feed[] {
	const out: Feed[] = [];
	const byLogin = new Map<string, number>();
	for (const a of answers)
		for (const account of a.accounts) {
			const f = { machine: a.machine, account };
			// Not yet answered by GitHub: nothing says which account it is.
			if (!account.login) {
				out.push(f);
				continue;
			}
			const i = byLogin.get(account.login);
			if (i === undefined) {
				byLogin.set(account.login, out.length);
				out.push(f);
			} else if (account.fetched_ms > out[i].account.fetched_ms) out[i] = f;
		}
	return out;
}

const onHead = (r: Row, h: Head) => Object.entries(r.workspace.repos ?? {}).some(([project, repo]) => repo === h.repo && r.workspace.branches?.[project] === h.branch);

/** The agents whose sandbox has the pull request's branch checked out. */
export function agentsOf(item: GhItem, rows: Row[]): Row[] {
	const h = item.head;
	return h ? rows.filter((r) => onHead(r, h)) : [];
}

const all = (a: GhAccount) => [...a.needs, ...a.mine, ...a.agents];

/** The pull request on the agent's branch, from whichever account lists it. */
export function pullOf(row: Row, feeds: Feed[]): { feed: Feed; item: GhItem } | undefined {
	for (const feed of feeds)
		for (const item of all(feed.account))
			if (item.kind === "pull" && item.head && onHead(row, item.head)) return { feed, item };
	return undefined;
}

/** Pull requests on agents' branches: those the answering machine found for
 * its own agents, and any other of the account's on an agent's branch. */
export function agentPulls(feed: Feed, rows: Row[]): GhItem[] {
	const seen = new Set<string>();
	const out: GhItem[] = [];
	for (const i of [...feed.account.agents, ...feed.account.needs, ...feed.account.mine]) {
		const k = `${i.repo}#${i.number}`;
		if (seen.has(k) || (!feed.account.agents.includes(i) && agentsOf(i, rows).length === 0)) continue;
		seen.add(k);
		out.push(i);
	}
	return out.sort((a, b) => b.updated.localeCompare(a.updated));
}

/** What one of the GitHub lists holds for an account. */
export function listItems(feed: Feed, list: GhList, rows: Row[]): GhItem[] {
	return list === "needs" ? feed.account.needs : list === "mine" ? feed.account.mine : agentPulls(feed, rows);
}

export function findItem(feeds: Feed[], repo: string, number: number): { feed: Feed; item: GhItem } | undefined {
	for (const feed of feeds) {
		const item = all(feed.account).find((i) => i.repo === repo && i.number === number);
		if (item) return { feed, item };
	}
	return undefined;
}

type Wants = Pick<GhItem, "number" | "checks" | "review" | "mergeable" | "new_comments">;

/** What an agent started on a pull request is asked to do: what it needs most first. */
export function startPrompt(p: Wants, base?: string): string {
	const n = `pull request #${p.number}`;
	const comments = p.review === "changes_requested" || p.new_comments > 0;
	const checks = p.checks === "fail";
	const conflicts = p.mergeable === "conflicting";
	const ask = comments
		? `Address the review comments on ${n}${checks ? ", then fix its failing checks" : ""}`
		: checks
			? `Fix the failing checks on ${n}`
			: conflicts
				? `Resolve the merge conflicts of ${n}${base ? ` with ${base}` : ""}`
				: `Look at ${n} and carry on with it`;
	return `${ask}.`;
}

export const REASON: Record<Reason, string> = {
	review_requested: "Review requested",
	changes_requested: "Changes requested",
	checks_failing: "Checks failing",
	conflicts: "Conflicts",
	new_comments: "New comments",
	mentioned: "Mentioned",
	assigned: "Assigned",
};

/** GitHub's UTC timestamp in Unix milliseconds; 0 if unreadable. */
export function ghMs(iso: string): number {
	const t = Date.parse(iso);
	return Number.isNaN(t) ? 0 : t;
}

/** What a GitHub list shows of an item: a pull request, an issue, or a pull request someone asks the person to review. */
export type GhKind = "pull" | "issue" | "review";

/** How a GitHub list is narrowed; an empty field keeps everything. */
export interface GhFilter {
	org: string;
	repo: string;
	kind: GhKind | "";
	text: string;
	/** Only what one of the person's GitHub accounts opened. */
	mine: boolean;
}

export const NO_FILTER: GhFilter = { org: "", repo: "", kind: "", text: "", mine: false };

const orgOf = (repo: string) => repo.split("/")[0];

/** The filter with another organization; a repository outside it is let go. */
export function chooseOrg(f: GhFilter, org: string): GhFilter {
	return { ...f, org, repo: !org || orgOf(f.repo) === org ? f.repo : "" };
}

export function kindOf(i: GhItem): GhKind {
	return i.kind === "issue" ? "issue" : i.reasons?.includes("review_requested") ? "review" : "pull";
}

/** The items that pass every part of the filter. Words match the title, repository or number; `me` is the logins of
 * the person's GitHub accounts, which "created by me" matches against each item's author. */
export function filterItems(items: GhItem[], f: GhFilter, me: string[] = []): GhItem[] {
	const q = f.text.trim().toLowerCase();
	const mine = new Set(me.map((l) => l.toLowerCase()));
	return items.filter(
		(i) =>
			(!f.org || orgOf(i.repo) === f.org) &&
			(!f.repo || i.repo === f.repo) &&
			(!f.kind || kindOf(i) === f.kind) &&
			(!f.mine || mine.has(i.author.toLowerCase())) &&
			(!q || `${i.title} ${i.repo} #${i.number}`.toLowerCase().includes(q)),
	);
}

/** How many items each kind tab holds under the rest of the filter (the chosen kind aside), and all of them. */
export function kindCounts(items: GhItem[], f: GhFilter, me: string[] = []): Record<"all" | GhKind, number> {
	const kept = filterItems(items, { ...f, kind: "" }, me);
	const n = { all: kept.length, pull: 0, review: 0, issue: 0 };
	for (const i of kept) n[kindOf(i)]++;
	return n;
}

/** The kinds each list can hold: the person's own pull requests are only pull requests. */
const KINDS: Record<GhList, GhKind[]> = { needs: ["pull", "review", "issue"], mine: [], agents: [] };

const sorted = (xs: string[]) => [...new Set(xs.filter(Boolean))].sort();

/** The lists where "created by me" narrows: the person's own pull requests are all theirs already. */
const BY_ME: Record<GhList, boolean> = { needs: true, mine: false, agents: false };

/** What the filters offer for a list: its organizations, the repositories of the chosen one, its kinds, and whether
 * "created by me". A choice the list no longer holds stays offered. */
export function filterChoices(items: GhItem[], list: GhList, f: GhFilter): { orgs: string[]; repos: string[]; kinds: GhKind[]; byMe: boolean } {
	const repos = items.map((i) => i.repo);
	return {
		orgs: sorted([...repos.map(orgOf), f.org]),
		repos: sorted([...repos, f.repo].filter((r) => !f.org || orgOf(r) === f.org)),
		kinds: KINDS[list],
		byMe: BY_ME[list],
	};
}

type Store = Pick<Storage, "getItem" | "setItem">;
const filterKey = (list: GhList) => `dine.gh-filter.${list}`;
const text = (v: unknown) => (typeof v === "string" ? v : "");

/** The list's last filter in this browser; anything unreadable is no filter. */
export function savedFilter(store: Store, list: GhList): GhFilter {
	try {
		const v: unknown = JSON.parse(store.getItem(filterKey(list)) ?? "null");
		if (!v || typeof v !== "object" || Array.isArray(v)) return NO_FILTER;
		const o = v as Record<string, unknown>;
		const kind = KINDS[list].find((k) => k === o.kind) ?? "";
		return { org: text(o.org), repo: text(o.repo), kind, text: text(o.text), mine: BY_ME[list] && o.mine === true };
	} catch {
		return NO_FILTER;
	}
}

/** Remembers the list's filter in this browser, when the browser lets it. */
export function saveFilter(store: Store, list: GhList, f: GhFilter) {
	try {
		store.setItem(filterKey(list), JSON.stringify(f));
	} catch {}
}
