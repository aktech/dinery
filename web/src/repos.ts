// Repository addresses. Machines report each project by name only, so the
// address comes from the ones this device started agents with.

import type { RepoInfo, Request, Response } from "./types";

const RECENT = "dine.recentRepos";
let extra: string[] = [];

/** An address this device started an agent with, and when (ms; 0 if unknown). */
export interface RecentStart {
	url: string;
	at: number;
}

/** Addresses this device started agents with, newest first. */
export function recentStarts(): RecentStart[] {
	try {
		const saved: unknown[] = JSON.parse(localStorage.getItem(RECENT) ?? "[]");
		// Before times were kept, each entry was the bare address.
		return saved.map((e) => (typeof e === "string" ? { url: e, at: 0 } : (e as RecentStart)));
	} catch {
		return [];
	}
}

/** Keeps the addresses an agent just started with, and when, for the list and for naming projects. */
export function remember(urls: string[], now = Date.now()) {
	try {
		const next = [...urls.map((url) => ({ url, at: now })), ...recentStarts().filter((r) => !urls.includes(r.url))].slice(0, 20);
		localStorage.setItem(RECENT, JSON.stringify(next));
	} catch {}
}

/** Addresses known for this session only (the demo's), never stored. */
export function knowRepos(urls: string[]) {
	extra = urls;
}

/** Every address this device can name projects from. */
export function knownRepos(): string[] {
	return [...recentStarts().map((r) => r.url), ...extra];
}

/** The first address in `text` (space separated) that is not https://host/path, or null. */
export function badRepo(text: string): string | null {
	return text.split(/\s+/).find((u) => u && !/^https:\/\/[^\s/]+\/.+/.test(u)) ?? null;
}

/** `bad` as an https:// address when it was typed bare or with http://, else null. */
export function withHttps(bad: string): string | null {
	const rest = bad.replace(/^http:\/\//, "");
	// Another scheme, or an ssh address like git@host:owner/repo.
	if (/^[a-z][a-z0-9+.-]*:|@/i.test(rest)) return null;
	const fixed = `https://${rest}`;
	return badRepo(fixed) ? null : fixed;
}

/** "owner/name" of a repository address. */
export function repoName(url: string): string {
	return url.replace(/\.git$/, "").replace(/\/$/, "").split("/").slice(-2).join("/");
}

/** How a project reads: "owner/name" and a GitHub flag when a known address matches its name. */
export function repoFor(project: string, urls: string[]): { label: string; github: boolean } {
	const url = urls.find((u) => repoName(u).split("/").pop() === project);
	return url ? { label: repoName(url), github: hostOf(url) === "github.com" } : { label: project, github: false };
}

function hostOf(url: string): string | null {
	try {
		return new URL(url).hostname.toLowerCase();
	} catch {
		return null;
	}
}

/** How many options the list shows at once; typing narrows it. */
export const MAX_OPTIONS = 50;

export interface RepoOption extends RepoInfo {
	url: string;
	/** This device started an agent with it lately. */
	recent: boolean;
	/** Its last activity: the later of its last push and its last start here (ISO; empty if neither). */
	active: string;
	/** Typed as owner/name, not (yet) in the account's list. */
	typed: boolean;
}

const githubUrl = (name: string) => `https://github.com/${name}`;

/** Owner/name of a pasted GitHub address, or the text unchanged. */
function asName(text: string): string {
	const m = /^https:\/\/github\.com\/(.+?)(?:\.git)?\/?$/i.exec(text.trim());
	return m ? m[1] : text;
}

/** The owner/name typed (or pasted as a GitHub address) when `repos` lacks it, else null: it is worth asking GitHub for. */
export function lookupName(query: string, repos: RepoInfo[]): string | null {
	const name = asName(query).trim();
	if (!/^[\w.-]+\/[\w.-]+$/.test(name)) return null;
	return repos.some((r) => r.name.toLowerCase() === name.toLowerCase()) ? null : name;
}

/**
 * What the dropdown offers for `query`: the account's repositories and the
 * ones this device started agents with, as one list, newest activity first.
 * Every word of the query must be in "owner/name". Chosen ones are left out.
 */
export function repoOptions(o: { repos: RepoInfo[]; recent: RecentStart[]; query: string; chosen: string[] }): RepoOption[] {
	const words = asName(o.query).toLowerCase().split(/\s+/).filter(Boolean);
	const started = new Map(o.recent.map((r) => [r.url, r.at]));
	const byUrl = new Map<string, RepoInfo>(o.repos.map((r) => [githubUrl(r.name), r]));
	for (const r of o.recent) if (!byUrl.has(r.url)) byUrl.set(r.url, { name: repoName(r.url), private: false, fork: false, archived: false, pushed: "" });
	const taken = new Set(o.chosen);
	const time = (iso: string) => (iso ? Date.parse(iso) || 0 : 0);
	const all: RepoOption[] = [...byUrl]
		.filter(([url]) => !taken.has(url))
		.map(([url, r]) => {
			const at = started.get(url) ?? 0;
			const active = at > time(r.pushed) ? new Date(at).toISOString() : r.pushed;
			return { ...r, url, recent: started.has(url), active, typed: false };
		});
	all.sort((a, b) => time(b.active) - time(a.active));
	const found = all.filter((r) => words.every((w) => r.name.toLowerCase().includes(w)));
	// Any owner/name may be picked, even one the list does not hold (renamed or new).
	const typed = lookupName(o.query, [...byUrl.values()]);
	if (typed && !taken.has(githubUrl(typed))) found.unshift({ name: typed, url: githubUrl(typed), private: false, fork: false, archived: false, pushed: "", recent: false, active: "", typed: true });
	return found.slice(0, MAX_OPTIONS);
}

/** A word in the field: an address, a plain name (a search, else an empty project of that name), or an address to fix. */
export type Word = { kind: "url"; url: string } | { kind: "name"; name: string } | { kind: "bad"; text: string };

/** What `word` is. owner/name is a GitHub repository, spelled as in `repos` when listed there. */
export function readWord(word: string, repos: RepoInfo[]): Word {
	if (/^[\w.-]+$/.test(word)) return { kind: "name", name: word };
	// GitHub owners have no dots, so example.com/a is a host missing its https://.
	if (/^[a-z0-9-]+\/[\w.-]+$/i.test(word)) {
		const listed = repos.find((r) => r.name.toLowerCase() === word.toLowerCase());
		return { kind: "url", url: githubUrl(listed?.name ?? word) };
	}
	return badRepo(word) ? { kind: "bad", text: word } : { kind: "url", url: word };
}

/**
 * The addresses to move out of the field into chips, and what stays in it.
 * Plain words always stay: they are a search. While typing (`finished`
 * false) only words finished by a space move; on Enter or leaving the field,
 * all do, a bad one too, so its error shows only then.
 */
export function takeAddresses(text: string, repos: RepoInfo[], finished: boolean): { add: string[]; rest: string } {
	const words = text.split(/\s+/);
	const last = finished ? "" : (words.pop() ?? "");
	const add: string[] = [];
	const kept: string[] = [];
	for (const w of words.filter(Boolean)) {
		const r = readWord(w, repos);
		if (r.kind === "name") kept.push(w);
		else add.push(r.kind === "url" ? r.url : r.text);
	}
	if (add.length === 0) return { add, rest: finished ? kept.join(" ") : text };
	return { add, rest: kept.length && !finished ? `${kept.join(" ")} ${last}` : kept.join(" ") || last };
}

/** The plain words left in the field: a start makes an empty project of each. */
export function draftNames(draft: string): string[] {
	return draft.split(/\s+/).filter((w) => w && readWord(w, []).kind === "name");
}

/** The highlighted option after an arrow key, wrapping at both ends; -1 is none. */
export function moveActive(i: number, count: number, key: "ArrowDown" | "ArrowUp"): number {
	if (count === 0) return -1;
	if (key === "ArrowDown") return (i + 1) % count;
	return i <= 0 ? count - 1 : i - 1;
}

/** What a row says beside "owner/name": when GitHub last saw a push to it (a start here is marked "recent" instead). */
export function optionMeta(o: RepoOption, now: number): string {
	return o.typed ? "not in your list" : since(o.pushed, now);
}

/** The owner's avatar asked of GitHub at `size` pixels, or null unless it is on GitHub's avatar host. */
export function ownerAvatar(url: string | undefined, size: number): string | null {
	if (!url?.startsWith("https://avatars.githubusercontent.com/")) return null;
	const u = new URL(url);
	u.searchParams.set("s", String(size));
	return u.href;
}

// Owners with a picture of their own, by lower-case name: the demo's fictional orgs, which GitHub must not be asked about.
const ownerPictures = new Map<string, string>();

/** Shows `image` for every repository of `owner` (any case) instead of asking GitHub. */
export function setOwnerPicture(owner: string, image: string): void {
	ownerPictures.set(owner.toLowerCase(), image);
}

/** A chosen repository's owner avatar at `size` pixels: the owner's own picture when it has one, else the listed
 * repository's, else GitHub's by the owner's name (it serves users and organizations alike); null for an address off GitHub. */
export function chipAvatar(url: string, repos: RepoInfo[], size: number): string | null {
	const m = /^https:\/\/github\.com\/([A-Za-z0-9-]{1,39})\/[^/]+$/.exec(url.replace(/\.git$/, "").replace(/\/$/, ""));
	if (!m) return null;
	const own = ownerPictures.get(m[1].toLowerCase());
	if (own) return own;
	const name = repoName(url).toLowerCase();
	const listed = repos.find((r) => r.name.toLowerCase() === name);
	return (listed?.avatar && ownerAvatar(listed.avatar, size)) || `https://avatars.githubusercontent.com/${m[1]}?s=${size}`;
}

/** "3d ago" for a push time; empty when it was never pushed to. */
export function since(iso: string, now: number): string {
	const t = Date.parse(iso);
	if (!iso || Number.isNaN(t)) return "";
	const minutes = Math.floor((now - t) / 60_000);
	if (minutes < 1) return "just now";
	if (minutes < 60) return `${minutes}m ago`;
	const hours = Math.floor(minutes / 60);
	if (hours < 24) return `${hours}h ago`;
	const days = Math.floor(hours / 24);
	if (days < 30) return `${days}d ago`;
	if (days < 365) return `${Math.floor(days / 30)}mo ago`;
	return `${Math.floor(days / 365)}y ago`;
}

export type RepoList = { state: "loading" } | { state: "ready"; repos: RepoInfo[]; loading: boolean } | { state: "off"; hint: string };

/** The reply to `github_repos` (or the failure of the request) as the picker shows it. */
export function repoListFrom(r: Response | Error): RepoList {
	if (!(r instanceof Error) && r.result === "repos") return { state: "ready", repos: r.repos, loading: r.loading ?? false };
	if (r instanceof Error) return { state: "off", hint: "This machine does not list repositories yet. Paste an address instead." };
	const message = r.result === "error" ? r.message : "";
	if (/no GitHub credential/i.test(message)) return { state: "off", hint: "Connect GitHub to pick from your repositories: add a github credential under Sandbox settings." };
	return { state: "off", hint: `Could not list your GitHub repositories: ${message || "unexpected reply"}. Paste an address instead.` };
}

/** What the picker shows after `r`, given what it shows now: a known list stays through a failure, unless GitHub is no longer connected. */
export function nextRepoList(prev: RepoList, r: Response | Error): RepoList {
	const next = repoListFrom(r);
	const disconnected = !(r instanceof Error) && r.result === "error" && /no GitHub credential/i.test(r.message);
	if (next.state === "off" && prev.state === "ready" && !disconnected) return { ...prev, loading: false };
	return next;
}

/**
 * Asks a machine for its repositories: shows `cached` at once, asks GitHub
 * afresh (the cache may lack renamed or new ones), and asks again while the
 * machine is still fetching. Each list shown replaces the one before.
 */
export async function watchRepos(o: { request: (req: Request) => Promise<Response>; cached: RepoInfo[] | null; show: (l: RepoList) => void; wait: () => Promise<boolean>; tries?: number }) {
	let shown: RepoList = o.cached ? { state: "ready", repos: o.cached, loading: true } : { state: "loading" };
	o.show(shown);
	for (let i = 0, tries = o.tries ?? 60; i <= tries; i++) {
		const req: Request = i === 0 ? { op: "github_repos", refresh: true } : { op: "github_repos" };
		shown = await o.request(req).then(
			(r) => nextRepoList(shown, r),
			(e: Error) => nextRepoList(shown, e),
		);
		o.show(shown);
		if (!(shown.state === "ready" && shown.loading) || !(await o.wait())) return;
	}
}

const CACHE = "dine.githubRepos.";

/** The last list `machine` gave, or null. */
export function cachedRepos(machine: string): RepoInfo[] | null {
	try {
		const saved = localStorage.getItem(CACHE + machine);
		return saved ? JSON.parse(saved) : null;
	} catch {
		return null;
	}
}

/** Keeps `repos` as the last list `machine` gave. */
export function cacheRepos(machine: string, repos: RepoInfo[]) {
	try {
		localStorage.setItem(CACHE + machine, JSON.stringify(repos));
	} catch {}
}
