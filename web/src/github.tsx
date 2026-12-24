// The GitHub section: the sidebar's counts and rows, the list of what needs
// the person, their pull requests and the agents', and one pull request's page.

import type { ComponentChildren } from "preact";
import { useEffect, useMemo, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { githubStore, type GhData } from "./github-store";
import { agentsOf, chooseOrg, filterChoices, filterItems, findItem, ghMs, kindCounts, listItems, NO_FILTER, pullOf, REASON, saveFilter, savedFilter, startPrompt, type Feed, type GhFilter, type GhKind } from "./github-view";
import { FilterChip } from "./filter-chip";
import { Combobox } from "./combobox";
import { Segmented } from "./segmented";
import { deviceStore } from "./theme";
import { goTo, Link } from "./link";
import { GitHubMark } from "./logos/marks";
import { renderMarkdown } from "./markdown";
import { elapsed, rows, subtitle, type Row } from "./model";
import { HeaderActions } from "./page-header";
import type { Checks, GhComment, GhItem, GhPull, RepoInfo, ReviewState } from "./types";
import { Face } from "./avatar-view";
import { chipAvatar } from "./repos";
import { Button, ButtonLink, Icon } from "./ui";
import { ghList, type GhList } from "./view";
import "./github.css";

export function useGithub(dine: Dine): GhData {
	const store = githubStore(dine);
	const [, tick] = useState(0);
	useEffect(() => store.subscribe(() => tick((n) => n + 1)), [store]);
	return store.data;
}

const CHECKS: Record<Checks, { icon: typeof Icon.pass; label: string } | null> = {
	pass: { icon: Icon.pass, label: "Checks pass" },
	fail: { icon: Icon.fail, label: "Checks failing" },
	pending: { icon: Icon.pending, label: "Checks running" },
	none: null,
};

const REVIEW: Record<ReviewState, string | null> = {
	approved: "Approved",
	changes_requested: "Changes requested",
	required: "Review required",
	none: null,
};

/** The checks and review marks of a row, each with its words for screen readers and on hover. */
function Marks({ i }: { i: GhItem }) {
	const c = CHECKS[i.checks];
	const r = REVIEW[i.review];
	return (
		<span class="gh-marks">
			{i.draft && (
				<span class="gh-mark tone-quiet" title="Draft" role="img" aria-label="Draft">
					<Icon.draft size={14} />
				</span>
			)}
			{c && (
				<span class={`gh-mark checks-${i.checks}`} title={c.label} role="img" aria-label={c.label}>
					<c.icon size={14} />
				</span>
			)}
			{r && i.review !== "required" && (
				<span class={`gh-mark review-${i.review}`} title={r} role="img" aria-label={r}>
					{i.review === "approved" ? <Icon.check size={14} /> : <Icon.comment size={14} />}
				</span>
			)}
			{i.mergeable === "conflicting" && (
				<span class="gh-mark checks-fail" title="Merge conflicts" role="img" aria-label="Merge conflicts">
					<Icon.merge size={14} />
				</span>
			)}
		</span>
	);
}

/** The repository owner's picture (the owner's own, else GitHub's), or its initial on a tile when there is none or it fails to load. */
function Owner({ i, size = 16 }: { i: GhItem; size?: number }) {
	const listed = i.avatar ? [{ name: i.repo, avatar: i.avatar } as RepoInfo] : [];
	return <Face image={chipAvatar(`https://github.com/${i.repo}`, listed, size * 2)} email={i.repo.split("/")[0]} size={size} lazy />;
}

const when = (iso: string, now: number) => elapsed(ghMs(iso), now) ?? "";
const pr = (i: GhItem) => ({ name: "github-pr" as const, repo: i.repo, number: i.number });

const LIST_ICON: Record<GhList, typeof Icon.pull> = { needs: Icon.alert, mine: Icon.pull, agents: Icon.bot };
const SUB: Record<GhList, string> = {
	needs: "Pull requests and issues where you're the next step.",
	mine: "Your open pull requests, on every account.",
	agents: "Open pull requests on your agents' branches.",
};
const EMPTY: Record<GhList, string> = {
	needs: "Nothing needs you right now.",
	mine: "No open pull requests of yours.",
	agents: "No open pull request is on an agent's branch.",
};

/** One row of a list: an unread dot, a tile for its kind, title, repository, number and author, why it is here
 * (the first reason as a pill, the rest in words), the agents on it, and when it last changed. */
function ItemRow({ i, all, now, showReasons }: { i: GhItem; all: Row[]; now: number; showReasons?: boolean }) {
	const agents = agentsOf(i, all);
	const said = (r: NonNullable<GhItem["reasons"]>[number]) => (r === "new_comments" && i.new_comments ? `${i.new_comments} new ${i.new_comments === 1 ? "comment" : "comments"}` : REASON[r]);
	const [first, ...rest] = showReasons ? (i.reasons ?? []) : [];
	return (
		<li class={`gh-item${i.fresh ? " fresh" : ""}`}>
			<Link to={i.kind === "pull" ? pr(i) : { name: "github", list: "needs" }} class="gh-item-main" label={`${i.title}, ${i.repo} #${i.number}`}>
				<i class="gh-unread" role={i.fresh ? "img" : undefined} aria-label={i.fresh ? "New" : undefined} aria-hidden={i.fresh ? undefined : "true"} />
				<span class={`gh-kind is-${i.kind}`} aria-hidden="true">
					{i.kind === "issue" ? <Icon.issue size={16} /> : <Icon.pull size={16} />}
				</span>
				<span class="gh-item-text">
					<span class="gh-item-title">{i.title}</span>
					<span class="gh-item-sub">
						<span class="mono">
							{i.repo} #{i.number}
						</span>
						{i.kind === "issue" ? " · issue" : ""}
						{i.author ? ` · ${i.author}` : ""}
					</span>
				</span>
				{first && <span class={`gh-pill reason-${first}`}>{said(first)}</span>}
				{rest.length > 0 && <span class="gh-extra">{rest.map(said).join(" · ")}</span>}
				{!showReasons && <Marks i={i} />}
				<span class="gh-item-time mono">{when(i.updated, now)}</span>
			</Link>
			{agents.length > 0 && (
				<p class="gh-agents">
					{agents.map((a) => (
						<Link key={a.machine.id + a.agent.id} to={{ name: "agent", machine: a.machine.id, agent: a.agent.id }} class="gh-chip gh-chip-agent">
							<Icon.bot size={12} />
							{subtitle(a)}
						</Link>
					))}
				</p>
			)}
			{i.kind === "issue" && (
				<a class="gh-out" href={i.url} target="_blank" rel="noopener noreferrer" aria-label="Open on GitHub" title="Open on GitHub">
					<Icon.open size={16} />
				</a>
			)}
		</li>
	);
}

function Section({ title, items, all, now, empty, reasons }: { title: string; items: GhItem[]; all: Row[]; now: number; empty: ComponentChildren; reasons?: boolean }) {
	return items.length ? (
		<ul class="gh-items" aria-label={title}>
			{items.map((i) => (
				<ItemRow key={`${i.repo}#${i.number}`} i={i} all={all} now={now} showReasons={reasons} />
			))}
		</ul>
	) : (
		<>{empty}</>
	);
}

const KIND_LABEL: Record<GhKind, { label: string; icon: typeof Icon.pull }> = {
	pull: { label: "PRs", icon: Icon.pull },
	review: { label: "Reviews", icon: Icon.review },
	issue: { label: "Issues", icon: Icon.issue },
};

function kindIcon(k: GhKind) {
	const K = KIND_LABEL[k].icon;
	return <K size={15} />;
}

/** A compact dropdown of the filter bar: its icon, then the choice, or the field's name in muted ink when nothing is chosen. */
function FilterPick({ label, all, icon: I, value, values, onChange }: { label: string; all: string; icon: typeof Icon.pull; value: string; values: string[]; onChange: (v: string) => void }) {
	return (
		<Combobox class={`gh-pick${value ? " set" : ""}`} label={label} value={value} options={[{ value: "", label: all }, ...values.map((v) => ({ value: v, label: v }))]} onChange={onChange}>
			<I size={15} />
			<span class="gh-pick-text">{value || label}</span>
			<Icon.upDown size={14} />
		</Combobox>
	);
}

/** The bar above a list: kind tabs with their counts, then a search and the repository menu, all applied together. */
function FilterBar({ items, list, f, set, me }: { items: GhItem[]; list: GhList; f: GhFilter; set: (f: GhFilter) => void; me: string[] }) {
	const c = filterChoices(items, list, f);
	const n = kindCounts(items, f, me);
	const on = !!(f.org || f.repo || f.kind || f.text.trim() || f.mine);
	const count = (label: string, k: number) => (
		<>
			{label}
			<span class="gh-n">{k}</span>
		</>
	);
	return (
		<div class="gh-filters" role="search" aria-label={`Filter ${ghList(list).label}`}>
			{c.kinds.length > 0 && <Segmented class="gh-kinds" label="Kind" value={f.kind} options={[{ value: "" as const, label: count("All", n.all) }, ...c.kinds.map((k) => ({ value: k, label: count(KIND_LABEL[k].label, n[k]) }))]} onChange={(kind) => set({ ...f, kind })} />}
			<span class="gh-gap" />
			<label class="gh-find">
				<Icon.search size={15} />
				<input type="search" aria-label="Filter by title, repository or number" placeholder="Filter by title, repo or #" value={f.text} onInput={(e) => set({ ...f, text: e.currentTarget.value })} autoCapitalize="off" autoCorrect="off" spellcheck={false} />
			</label>
			{c.byMe && (
				<button type="button" class="fchip-btn gh-byme" aria-pressed={f.mine} title="Only what your GitHub account opened" onClick={() => set({ ...f, mine: !f.mine })}>
					<Icon.user size={14} />
					Created by me
				</button>
			)}
			<FilterChip<string> quiet class="gh-repos" label="Repository" value={f.repo} options={[{ value: "", label: "All repos" }, ...c.repos.map((r) => ({ value: r, label: r }))]} onChange={(repo) => set(chooseOrg({ ...f, repo }, ""))} />
			{on && (
				<Button class="btn-quiet gh-clear" icon={Icon.close} onClick={() => set(NO_FILTER)}>
					Clear
				</Button>
			)}
		</div>
	);
}

/** A list the filters emptied: say so, and offer to show everything again. */
function NoMatch({ reset }: { reset: () => void }) {
	return (
		<div class="gh-nomatch" role="status">
			<Icon.noMatch size={20} />
			<p class="hint">Nothing here matches these filters.</p>
			<Button class="btn-quiet" icon={Icon.close} onClick={reset}>
				Clear filters
			</Button>
		</div>
	);
}

/** What the last fetch said, when it did not go well. */
function FeedNote({ f, now }: { f: Feed; now: number }) {
	const a = f.account;
	const held = a.limited_until && a.limited_until * 1000 > now ? new Date(a.limited_until * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : null;
	if (!a.error && !held) return null;
	return (
		<p class="gh-note tone-bad" role="status">
			<Icon.alert size={14} />
			{a.error ?? "GitHub's hourly limit is nearly used up"}
			{held ? `. Asking again at ${held}.` : "."}
		</p>
	);
}

/** /github/<list>: per account, one list: what needs the person, their pull requests, or the agents'. */
export function GithubPage({ dine, list }: { dine: Dine; list: GhList }) {
	const data = useGithub(dine);
	const all = rows(dine);
	const now = Date.now();
	const [busy, setBusy] = useState(false);
	// Each list's filter, read from this browser the first time the list shows.
	const [filters, setFilters] = useState<Partial<Record<GhList, GhFilter>>>({});
	const filterable = list !== "agents";
	const f = filterable ? (filters[list] ?? savedFilter(deviceStore, list)) : NO_FILTER;
	const setFilter = (next: GhFilter) => {
		saveFilter(deviceStore, list, next);
		setFilters((all) => ({ ...all, [list]: next }));
	};
	// The person's GitHub logins, one per account: "created by me" keeps what any of them opened.
	const me = data.feeds.map((feed) => feed.account.login).filter(Boolean);
	const total = data.feeds.reduce((n, feed) => n + listItems(feed, list, all).length, 0);
	const synced = data.feeds.length ? Math.min(...data.feeds.map((feed) => feed.account.fetched_ms)) : null;
	const refresh = async () => {
		setBusy(true);
		try {
			await githubStore(dine).reload(true);
		} finally {
			setBusy(false);
		}
	};
	return (
		<main class="content gh-page">
			<div class="gh-head">
				<div>
					<div class="gh-title">
						<h1>{ghList(list).label}</h1>
						{data.loaded && <span class={`gh-waiting mono${list === "needs" && total ? " warn" : ""}`}>{`${total} ${list === "needs" ? "waiting" : "open"}`}</span>}
					</div>
					<p class="sub">{SUB[list]}</p>
				</div>
				{data.feeds.length > 0 && (
					<Button class="btn-quiet gh-sync" icon={Icon.refresh} busy={busy} onClick={() => void refresh()} title="Ask GitHub again now">
						{synced !== null ? `Synced ${elapsed(synced, now) ?? "just now"} ago` : "Sync now"}
					</Button>
				)}
			</div>
			{!data.loaded && data.feeds.length === 0 ? (
				<span class="skeleton" style="height: 320px" />
			) : data.feeds.length === 0 ? (
				<div class="panel empty-panel nothing-yet">
					<GitHubMark size={20} />
					<p class="hint">
						No machine holds a GitHub token yet. <Link to={{ name: "config", section: "credentials" }}>Add one in Settings</Link>: dine then shows your pull requests here and what needs you. The token stays on the machine.
					</p>
				</div>
			) : (
				<>
					{filterable && <FilterBar items={data.feeds.flatMap((feed) => listItems(feed, list, all))} list={list} f={f} set={setFilter} me={me} />}
					{data.feeds.map((feed) => {
						const items = listItems(feed, list, all);
						const shown = filterItems(items, f, me);
						return (
							<div key={`${feed.machine}/${feed.account.credential}`} class="gh-account">
								{data.feeds.length > 1 && (
									<h1 class="gh-account-head">
										{feed.account.avatar ? <Face image={feed.account.avatar} email={feed.account.login || feed.account.name} size={24} /> : <GitHubMark size={20} />}
										{feed.account.login || feed.account.name}
									</h1>
								)}
								<FeedNote f={feed} now={now} />
								<Section title={ghList(list).label} items={shown} all={all} now={now} reasons={list === "needs"} empty={items.length ? <NoMatch reset={() => setFilter(NO_FILTER)} /> : <p class="hint gh-empty">{EMPTY[list]}</p>} />
							</div>
						);
					})}
				</>
			)}
		</main>
	);
}

const md = (text: string) => ({ __html: renderMarkdown(text) });

function CommentView({ c, now }: { c: GhComment; now: number }) {
	const html = useMemo(() => md(c.body), [c.body]);
	return (
		<div class="gh-comment">
			<p class="gh-comment-head">
				<b>{c.author || "ghost"}</b> <small>{when(c.at, now)} ago</small>
			</p>
			<div class="gh-md" dangerouslySetInnerHTML={html} />
		</div>
	);
}

/** /github/pr/<owner>/<repo>/<n>: the pull request, its checks and review comments, and what to do with it. */
export function PullPage({ dine, repo, number }: { dine: Dine; repo: string; number: number }) {
	const data = useGithub(dine);
	const all = rows(dine);
	const found = findItem(data.feeds, repo, number);
	const [pull, setPull] = useState<GhPull | null>(null);
	const [error, setError] = useState<string | null>(null);
	// The account listing it answers; one that does not list it may still see it.
	const feeds = found ? [found.feed, ...data.feeds.filter((f) => f !== found.feed)] : data.feeds;
	const key = feeds.map((f) => `${f.machine}/${f.account.credential}`).join(",");
	useEffect(() => {
		if (!feeds.length) return;
		let live = true;
		(async () => {
			let last: unknown = null;
			for (const f of feeds) {
				try {
					const p = await githubStore(dine).pull(f, repo, number);
					if (live) (setPull(p), setError(null));
					return;
				} catch (e) {
					last = e;
				}
			}
			if (live) setError(last instanceof Error ? last.message : String(last));
		})();
		return () => {
			live = false;
		};
	}, [repo, number, key]);
	const body = useMemo(() => (pull?.body.trim() ? md(pull.body) : null), [pull?.body]);
	const now = Date.now();
	if (!pull)
		return (
			<main class="content gh-page">
				{error || (data.loaded && !feeds.length) ? (
					<div class="panel empty-panel">
						<Icon.alert size={20} />
						<p class="hint">{error ?? "No machine holds a GitHub token that can see this pull request."}</p>
					</div>
				) : (
					<span class="skeleton" style="height: 320px" />
				)}
			</main>
		);
	const i = { ...pull.item, reasons: found?.item.reasons, new_comments: found?.item.new_comments ?? 0 };
	const agents = agentsOf(i, all);
	const open = pull.threads.filter((t) => !t.resolved);
	const prompt = startPrompt(i, pull.base);
	return (
		<main class="content gh-page gh-pull">
			<header class="gh-pull-head">
				<h1>
					{i.title} <span class="gh-num">#{i.number}</span>
				</h1>
				<p class="gh-pull-sub">
					<span class={`gh-state state-${pull.state}${i.draft ? " draft" : ""}`}>{i.draft ? "Draft" : pull.state[0].toUpperCase() + pull.state.slice(1)}</span>
					<Owner i={i} />
					<span>
						{i.repo} · {i.author || "ghost"} wants to merge <code>{i.head?.branch ?? "?"}</code> into <code>{pull.base}</code>
					</span>
					<span class="gh-diffstat">
						<span class="add">+{pull.additions}</span> <span class="del">−{pull.deletions}</span> · {pull.changed_files} {pull.changed_files === 1 ? "file" : "files"}
					</span>
				</p>
				{(i.reasons?.length ?? 0) > 0 && (
					<p class="gh-chips">
						{i.reasons!.map((r) => (
							<span key={r} class={`gh-chip reason-${r}`}>
								{REASON[r]}
							</span>
						))}
					</p>
				)}
				<div class="gh-actions">
					{agents.map((a) => (
						<ButtonLink key={a.machine.id + a.agent.id} to={{ name: "agent", machine: a.machine.id, agent: a.agent.id }} class="btn-primary" icon={Icon.bot}>
							Open agent{agents.length > 1 ? `: ${subtitle(a)}` : ""}
						</ButtonLink>
					))}
					{pull.state === "open" && pull.clone_url && i.head && (
						<ButtonLink to={{ name: "new", repo: pull.clone_url, branch: i.head.branch, prompt }} class={agents.length ? undefined : "btn-primary"} icon={Icon.plus}>
							Start an agent on this PR
						</ButtonLink>
					)}
					<ButtonLink href={i.url} icon={GitHubMark}>
						Open on GitHub
					</ButtonLink>
				</div>
			</header>

			<section class="gh-section" aria-label="Checks">
				<h2>
					<Icon.pass size={16} />
					Checks
					<b>{pull.checks.length}</b>
				</h2>
				{pull.checks.length ? (
					<ul class="gh-checks">
						{pull.checks.map((c, n) => {
							const m = CHECKS[c.state];
							return (
								<li key={n} class={`checks-${c.state}`}>
									{m ? <m.icon size={16} /> : <Icon.minus size={16} />}
									<span class="lbl">{c.name}</span>
									<small>{m?.label.replace("Checks ", "") ?? "skipped"}</small>
									{c.url && (
										<a href={c.url} target="_blank" rel="noopener noreferrer" aria-label={`Details of ${c.name}`} title="Details">
											<Icon.open size={14} />
										</a>
									)}
								</li>
							);
						})}
					</ul>
				) : (
					<p class="hint gh-empty">No checks ran on the last commit.</p>
				)}
			</section>

			<section class="gh-section" aria-label="Review comments">
				<h2>
					<Icon.comment size={16} />
					Review comments
					<b>{open.length} open</b>
				</h2>
				{pull.reviews.filter((r) => r.body.trim() || r.state === "approved" || r.state === "changes_requested").map((r, n) => (
					<div key={`r${n}`} class={`gh-review review-${r.state}`}>
						<p class="gh-comment-head">
							<b>{r.author || "ghost"}</b> {r.state === "approved" ? "approved" : r.state === "changes_requested" ? "requested changes" : "reviewed"} <small>{when(r.at, now)} ago</small>
						</p>
						{r.body.trim() && <div class="gh-md" dangerouslySetInnerHTML={md(r.body)} />}
					</div>
				))}
				{[...open, ...pull.threads.filter((t) => t.resolved)].map((t, n) => (
					<details key={`t${n}`} class={`gh-thread${t.resolved ? " resolved" : ""}`} open={!t.resolved}>
						<summary>
							<code>
								{t.path}
								{t.line ? `:${t.line}` : ""}
							</code>
							{t.resolved ? " · resolved" : t.outdated ? " · outdated" : ""}
						</summary>
						{t.comments.map((c, k) => (
							<CommentView key={k} c={c} now={now} />
						))}
					</details>
				))}
				{pull.reviews.length === 0 && pull.threads.length === 0 && <p class="hint gh-empty">No reviews yet.</p>}
			</section>

			{body && (
				<section class="gh-section" aria-label="Description">
					<h2>
						<Icon.file size={16} />
						Description
					</h2>
					<div class="gh-md" dangerouslySetInnerHTML={body} />
				</section>
			)}

			{pull.comments.length > 0 && (
				<section class="gh-section" aria-label="Conversation">
					<h2>
						<Icon.comment size={16} />
						Conversation
						<b>{pull.comments.length}</b>
					</h2>
					{pull.comments.map((c, n) => (
						<CommentView key={n} c={c} now={now} />
					))}
				</section>
			)}
		</main>
	);
}

/** The pull request on an agent's branch, as an item of its More menu (a phone's way to reach it). */
export function AgentPullItem({ dine, row }: { dine: Dine; row: Row }) {
	const it = pullOf(row, useGithub(dine).feeds)?.item;
	if (!it) return null;
	return (
		<button role="menuitem" onClick={() => goTo(pr(it))} title={it.title}>
			<Icon.pull size={16} />
			<span>Pull request #{it.number}</span>
			<Marks i={it} />
		</button>
	);
}

/** The pull request on an agent's branch, for its footer. */
export function AgentPull({ dine, row }: { dine: Dine; row: Row }) {
	const it = pullOf(row, useGithub(dine).feeds)?.item;
	if (!it) return null;
	return (
		<span class="foot-item foot-pull">
			<Link to={pr(it)} class="foot-link gh-foot" label={`Pull request #${it.number}: ${it.title}`}>
				<Icon.pull size={13} />#{it.number}
			</Link>
			<Marks i={it} />
		</span>
	);
}
