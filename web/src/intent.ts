// The command bar's proposals: what the model is told it may name, and its
// answer checked against what exists. Every name the model gives is looked
// up; one that is not there is dropped and said, never guessed. What the
// sentence did not say stays unset, so the New agent form keeps its own
// defaults. A proposal only fills the form: nothing starts until the person
// presses Start.

import catalogue from "../../crates/dine-proto/src/connectors.json" with { type: "json" };
import { credHosts, credLabel } from "./cred-identity.ts";
import { DEV_HOSTS, netLabel, validHost } from "./network.ts";
import type { ConnectorProvider, CredInfo, Network } from "./types";

const providers = (catalogue as { providers: ConnectorProvider[] }).providers;

/** What exists, as the app holds it, for the chosen machine. */
export interface Known {
	machines: { id: string; name: string }[];
	repos: string[];
	/** Agent ids the machine can start. */
	agents: string[];
	creds: CredInfo[];
	workflows: { id: string; name: string }[];
	pages: { id: string; name: string }[];
	/** The names of the person's Chrome profiles. */
	browserProfiles?: string[];
}

/** The names sent with the sentence (`ProposeCatalog`): ids, and what each is. */
export interface Catalog {
	machines: string[];
	repos: string[];
	agents: string[];
	credentials: string[];
	connectors: string[];
	workflows: string[];
	pages: string[];
	browser_profiles: string[];
}

/** What a proposal fills in on New agent. Unset: the form's own default. */
export interface ProposedFill {
	prompt?: string;
	repos: string[];
	agent?: string;
	/** A machine id. */
	machine?: string;
	/** Credential ids. Unset: the defaults; a list, even empty: exactly those. */
	credentials?: string[];
	network?: Network;
	delegate?: number;
	/** Some of the person's Chrome profiles, by name; the first is the one the agent's browser tools drive. */
	browser_profiles?: string[];
	/** A workflow to start from. */
	from?: string;
	/** For a new workflow or schedule: its name. */
	name?: string;
	/** For a new workflow or schedule: when it runs, a cron line or one local `YYYY-MM-DDTHH:MM`. */
	when?: ProposedWhen;
}

export type ProposedWhen = { kind: "cron"; expr: string } | { kind: "at"; local: string };

export interface Proposal {
	kind: "start_agent" | "start_workflow" | "create_workflow" | "open_page" | "create_schedule" | "none";
	fill: ProposedFill;
	/** A page id, for open_page. */
	page?: string;
	/** A model the sentence named: New agent has no model field, so it is only shown. */
	model: string | null;
	/** What the model named that does not exist, as "credential x". */
	dropped: string[];
}

const credId = (c: CredInfo) => c.id || c.name;

/** The hosts connector `id` reaches: every host of its scopes, sorted. Empty for an unknown one. */
export function connectorHosts(id: string): string[] {
	const p = providers.find((x) => x.id === id);
	return p ? [...new Set(p.scopes.flatMap((s) => s.hosts))].sort() : [];
}

/** A network in a few words: "Google APIs only" when it is exactly a connector's hosts. */
export function reachLabel(n: Network): string {
	if (n.allowlist && n.allow.length) {
		const want = [...n.allow].sort().join(" ");
		const p = providers.find((x) => connectorHosts(x.id).join(" ") === want);
		if (p) return `${p.name} APIs only`;
	}
	return netLabel(n);
}

/** At most this many repositories go with a sentence: a fleet can have thousands. */
export const REPO_CANDIDATES = 25;

/** Words that say what to do, not which repository: never used to pick one. */
const COMMON = new Set("the and for with that this into from about only should must start new agent agents run make create open use using please can could would want need fix add update repo repos repository repositories code project task work it its my our your all any some also just".split(" "));

/**
 * The repositories sentence `text` is about, best first, at most
 * REPO_CANDIDATES: a word that is a repository's whole name (or owner/name)
 * first, then one that is a part of its name ("inbox" in inbox-tools), then
 * one inside its name. Common words pick none.
 */
export function relevantRepos(repos: string[], text: string): string[] {
	const linked = linkedRepos(text).map((u) => u.replace("https://github.com/", ""));
	const words = [...new Set([...linked, ...text.toLowerCase().split(/[^a-z0-9._/-]+/)])].map((w) => w.replace(/^[./-]+|[./-]+$/g, "")).filter((w) => w.length >= 3 && !COMMON.has(w));
	const score = (url: string) => {
		const full = url.toLowerCase().replace(/^https?:\/\/[^/]+\//, "").replace(/\.git$/, "");
		const name = full.split("/").pop() ?? full;
		const parts = name.split(/[-_.]/);
		return Math.max(0, ...words.map((w) => (w === full || w === name ? 100 : parts.includes(w) ? 10 : w.length >= 4 && name.includes(w) ? 2 : 0)));
	};
	return repos
		.map((url, i) => ({ url, i, s: score(url) }))
		.filter((x) => x.s > 0)
		.sort((a, b) => b.s - a.s || a.i - b.i)
		.slice(0, REPO_CANDIDATES)
		.map((x) => x.url);
}

/** What goes with sentence `text`: every machine, agent, credential, connector, workflow and page, and only the repositories it is about. */
export function catalogOf(k: Known, text = ""): Catalog {
	return {
		machines: k.machines.map((m) => m.name),
		repos: relevantRepos(k.repos, text),
		agents: k.agents,
		credentials: k.creds.map((c) => `${credId(c)}: ${credLabel(c).title}${c.tags?.length ? `, tags: ${c.tags.join(", ")}` : ""}, reaches ${credHosts(c).join(", ")}`),
		connectors: providers.map((p) => `${p.id}: ${p.name} APIs, ${connectorHosts(p.id).join(", ")}`),
		workflows: k.workflows.map((w) => `${w.id}: ${w.name}`),
		pages: k.pages.map((p) => `${p.id}: ${p.name}`),
		browser_profiles: k.browserProfiles ?? [],
	};
}

const KINDS = ["start_agent", "start_workflow", "create_workflow", "open_page", "create_schedule"] as const;
const str = (v: unknown): string | null => (typeof v === "string" && v.trim() ? v.trim() : null);
const strs = (v: unknown): string[] => (Array.isArray(v) ? v.flatMap((x) => (str(x) ? [str(x)!] : [])) : []);

/** The model's answer `a` checked against `k`. Anything malformed counts as not said. */
export function proposalOf(a: unknown, k: Known): Proposal {
	const none: Proposal = { kind: "none", fill: { repos: [] }, model: null, dropped: [] };
	if (!a || typeof a !== "object") return none;
	const o = a as Record<string, unknown>;
	const kind = KINDS.find((x) => x === o.kind);
	if (!kind) return none;
	const dropped: string[] = [];
	/** What `name` is when `find` finds it; else it is dropped and said. */
	const keep = <T>(what: string, name: string | null, find: (n: string) => T | undefined): T | undefined => {
		if (name === null) return undefined;
		const v = find(name);
		if (v === undefined) dropped.push(`${what} ${name}`);
		return v;
	};
	const fill: ProposedFill = { repos: [] };
	const prompt = str(o.prompt);
	if (prompt) fill.prompt = prompt;
	fill.repos = strs(o.repos).flatMap((r) => keep("repository", r, (n) => k.repos.find((x) => x === n || x.toLowerCase().endsWith(`/${n.toLowerCase()}`))) ?? []);
	fill.agent = keep("agent", str(o.agent), (n) => k.agents.find((x) => x === n));
	fill.machine = keep("machine", str(o.machine), (n) => k.machines.find((m) => m.name.toLowerCase() === n.toLowerCase() || m.id === n)?.id);
	if (Array.isArray(o.credentials)) fill.credentials = strs(o.credentials).flatMap((c) => keep("credential", c, (n) => k.creds.find((x) => credId(x) === n || x.name === n)) ?? []).map(credId);
	fill.network = networkOf(o.network, dropped);
	if (typeof o.delegate === "boolean") fill.delegate = o.delegate ? 1 : 0;
	const profiles = strs(o.browser_profiles).flatMap((p) => keep("Chrome profile", p, (n) => k.browserProfiles?.find((x) => x === n)) ?? []);
	if (profiles.length) fill.browser_profiles = profiles;
	const workflow = keep("workflow", str(o.workflow), (n) => k.workflows.find((w) => w.id === n));
	if (workflow) fill.from = workflow.id;
	if (kind === "create_workflow" || kind === "create_schedule") {
		const name = str(o.name);
		if (name) fill.name = name.slice(0, 60);
		fill.when = whenOf(o.when, dropped);
	}
	for (const key of Object.keys(fill) as (keyof ProposedFill)[]) if (fill[key] === undefined) delete fill[key];
	const model = str(o.model);
	if (kind === "start_workflow" && !fill.from) return { ...none, dropped };
	if (kind === "open_page") {
		const page = keep("page", str(o.page), (n) => k.pages.find((p) => p.id === n));
		return page ? { kind, fill, page: page.id, model, dropped } : { ...none, dropped };
	}
	return { kind, fill, model, dropped };
}

/** A five-field cron line: minute, hour, day, month, weekday. */
const CRON = /^(\S+\s+){4}\S+$/;
const CRON_FIELD = /^[\d*,/-]+$/;

function whenOf(v: unknown, dropped: string[]): ProposedWhen | undefined {
	if (!v || typeof v !== "object") return undefined;
	const w = v as Record<string, unknown>;
	if (w.kind === "cron") {
		const expr = str(w.cron);
		if (expr === null) return undefined;
		if (CRON.test(expr) && expr.split(/\s+/).every((f) => CRON_FIELD.test(f))) return { kind: "cron", expr: expr.split(/\s+/).join(" ") };
		dropped.push(`time ${expr}`);
	} else if (w.kind === "at") {
		const at = str(w.at);
		if (at === null) return undefined;
		const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(at);
		if (m && +m[2] >= 1 && +m[2] <= 12 && +m[3] >= 1 && +m[3] <= 31 && +m[4] <= 23 && +m[5] <= 59) return { kind: "at", local: m[0] };
		dropped.push(`time ${at}`);
	}
	return undefined;
}

function networkOf(v: unknown, dropped: string[]): Network | undefined {
	if (!v || typeof v !== "object") return undefined;
	const n = v as Record<string, unknown>;
	switch (n.kind) {
		case "open":
			return { allowlist: false, allow: [], deny: [] };
		case "none":
			return { allowlist: true, allow: [], deny: [] };
		case "dev":
		case "only": {
			const hosts = strs(n.hosts).map((h) => h.toLowerCase());
			for (const h of hosts.filter((h) => !validHost(h))) dropped.push(`host ${h}`);
			const allow = hosts.filter(validHost);
			if (n.kind === "dev") return { allowlist: true, allow: [...DEV_HOSTS, ...allow.filter((h) => !DEV_HOSTS.includes(h))], deny: [] };
			return allow.length ? { allowlist: true, allow, deny: [] } : undefined;
		}
		case "connector": {
			const id = str(n.connector);
			const hosts = id ? connectorHosts(id) : [];
			if (id && !hosts.length) dropped.push(`connector ${id}`);
			return hosts.length ? { allowlist: true, allow: hosts, deny: [] } : undefined;
		}
	}
	return undefined;
}

/** The results with "Set it up" (`ask`) first when `q` reads as an instruction, so Enter proposes rather than opens a match. */
export function withAsk<T extends { danger?: boolean }>(found: T[], q: string, ask: T): T[] {
	return isInstruction(q, found.filter((h) => !h.danger).length) ? [ask, ...found] : found;
}

/** Whether `q` reads as an instruction rather than a place: three words or more, or two that find nothing. */
export function isInstruction(q: string, found: number): boolean {
	const words = q.trim().split(/\s+/).filter(Boolean).length;
	return words >= 3 || (words === 2 && found === 0);
}

/** The GitHub repositories sentence `text` links to ("github.com/o/r/pull/12"), as `https://github.com/o/r`, lower case, each once. */
export function linkedRepos(text: string): string[] {
	const found = [...text.matchAll(/github\.com\/([\w.-]+)\/([\w.-]+)/gi)].map((m) => `https://github.com/${m[1]}/${m[2].replace(/\.git$/i, "").replace(/\.+$/, "")}`.toLowerCase());
	return [...new Set(found)];
}

/** What exists for sentence `text`: `k`, plus the repositories the sentence links to, which the person named themselves. */
export function knownFor(k: Known, text: string): Known {
	const have = new Set(k.repos.map((r) => r.toLowerCase()));
	return { ...k, repos: [...linkedRepos(text).filter((r) => !have.has(r)), ...k.repos] };
}
