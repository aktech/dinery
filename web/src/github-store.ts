// The one copy of the GitHub section's feeds the app keeps: every online
// machine is asked for its accounts' feeds every minute while something shows
// them. The machines ask GitHub; the browser never holds a token.

import type { Dine } from "./dine";
import { mergeFeeds, type Feed } from "./github-view.ts";
import { inPlainWords } from "./machine-error.ts";
import type { GhAccount, GhPull } from "./types";

export interface GhData {
	feeds: Feed[];
	/** Every online machine has answered at least once. */
	loaded: boolean;
}

const EVERY_MS = 60_000;

export class GithubStore {
	data: GhData = { feeds: [], loaded: false };
	private answers = new Map<string, GhAccount[]>();
	private listeners = new Set<() => void>();
	private timer: ReturnType<typeof setInterval> | undefined;
	private unwatch: (() => void) | undefined;
	/** When a machine last answered, so a tab shown again knows whether its feeds are stale. */
	private answeredAt = 0;
	private onShow = () => {
		if (document.visibilityState !== "visible") return;
		if (Date.now() - this.answeredAt >= EVERY_MS) void this.reload();
		else this.askUnanswered();
	};
	private asking = new Set<string>();
	private dine: Dine;
	constructor(dine: Dine) {
		this.dine = dine;
	}

	subscribe(f: () => void): () => void {
		this.listeners.add(f);
		if (this.listeners.size === 1) {
			if (document.visibilityState === "visible") void this.reload();
			// A hidden tab asks nothing: every answer can cost a GitHub request.
			this.timer = setInterval(() => document.visibilityState === "visible" && void this.reload(), EVERY_MS);
			document.addEventListener("visibilitychange", this.onShow);
			// A machine that comes online later is asked when it does.
			this.unwatch = this.dine.subscribe(() => document.visibilityState === "visible" && this.askUnanswered());
		}
		return () => {
			this.listeners.delete(f);
			if (this.listeners.size === 0) {
				clearInterval(this.timer);
				document.removeEventListener("visibilitychange", this.onShow);
				this.unwatch?.();
			}
		};
	}

	private askUnanswered() {
		for (const s of this.dine.states.values()) if (s.link === "online" && !this.answers.has(s.machine.id) && !this.asking.has(s.machine.id)) void this.ask(s.machine.id, false);
	}

	private emit() {
		const online = [...this.dine.states.values()].filter((s) => s.link === "online");
		this.data = {
			feeds: mergeFeeds([...this.answers].map(([machine, accounts]) => ({ machine, accounts }))),
			loaded: online.every((s) => this.answers.has(s.machine.id)),
		};
		this.listeners.forEach((f) => f());
	}

	private async ask(machine: string, refresh: boolean) {
		const m = this.dine.states.get(machine);
		if (!m || m.link !== "online" || this.asking.has(machine)) return;
		this.asking.add(machine);
		try {
			const r = await this.dine.request(m.machine, refresh ? { op: "github_feed", refresh } : { op: "github_feed" });
			// A machine from before the GitHub section, or one that cannot answer, has no accounts.
			this.answers.set(machine, r.result === "github_feed" ? r.accounts : []);
		} catch {
			this.answers.set(machine, this.answers.get(machine) ?? []);
		} finally {
			this.asking.delete(machine);
			this.answeredAt = Date.now();
			this.emit();
		}
	}

	/** Asks every online machine; with `refresh`, they ask GitHub again now. */
	async reload(refresh = false) {
		await Promise.all([...this.dine.states.keys()].map((id) => this.ask(id, refresh)));
	}

	/** One pull request in full, from the machine whose account lists it; it then counts as looked at. */
	async pull(feed: Feed, repo: string, number: number): Promise<GhPull> {
		const m = this.dine.states.get(feed.machine);
		if (!m) throw new Error("The machine that holds this GitHub account is not connected.");
		const r = await this.dine.request(m.machine, { op: "github_pull", credential: feed.account.credential, repo, number, seen: true });
		if (r.result === "error") throw new Error(inPlainWords(r.message, m.machine.name));
		if (r.result !== "github_pull") throw new Error(`unexpected reply ${r.result}`);
		// What is new changed: the machine works it out again without asking GitHub.
		void this.ask(feed.machine, false);
		return r.pull;
	}
}

const stores = new WeakMap<Dine, GithubStore>();
export function githubStore(dine: Dine): GithubStore {
	let s = stores.get(dine);
	if (!s) stores.set(dine, (s = new GithubStore(dine)));
	return s;
}
