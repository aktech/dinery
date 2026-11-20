import { test } from "node:test";
import assert from "node:assert/strict";
import { formatRoute, parseRoute } from "./route.ts";
import { agentPulls, chooseOrg, filterChoices, filterItems, NO_FILTER, saveFilter, savedFilter, agentsOf, findItem, mergeFeeds, pullOf, startPrompt, type Feed, kindCounts } from "./github-view.ts";
import type { Row } from "./model.ts";
import type { GhAccount, GhItem, WorkspaceInfo } from "./types.ts";

const item = (repo: string, number: number, more: Partial<GhItem> = {}): GhItem => ({
	kind: "pull",
	repo,
	number,
	title: `PR ${number}`,
	url: `https://github.com/${repo}/pull/${number}`,
	author: "octocat",
	avatar: "",
	updated: "2026-11-23T10:00:00Z",
	draft: false,
	checks: "pass",
	review: "none",
	mergeable: "mergeable",
	fresh: false,
	new_comments: 0,
	...more,
});

const account = (login: string, fetched_ms: number, more: Partial<GhAccount> = {}): GhAccount => ({ credential: "github", name: "github", login, avatar: "", needs: [], mine: [], agents: [], fetched_ms, ...more });

const row = (machine: string, ws: string, repos: Record<string, string>, branches: Record<string, string>): Row => ({
	machine: { id: machine, name: machine, relay: "" },
	workspace: { id: ws, name: ws, state: "running", detail: null, projects: Object.keys(repos), agents: [], ports: [], policy: { network: { allowlist: false, allow: [], deny: [] }, credentials: [], mounts: [], cpus: 2, memory_mib: 1024 }, browser_port: null, repos, branches } as WorkspaceInfo,
	agent: { id: `${ws}:0`, harness: { kind: "claude" }, prompt: null, status: { state: "idle" } },
});

test("one account stored on two machines shows once, from the machine that asked GitHub last", () => {
	const feeds = mergeFeeds([
		{ machine: "m1", accounts: [account("octocat", 100), account("hubot", 50, { credential: "github-work", name: "github-work" })] },
		{ machine: "m2", accounts: [account("octocat", 200)] },
	]);
	assert.deepEqual(
		feeds.map((f) => [f.machine, f.account.login]),
		[
			["m2", "octocat"],
			["m1", "hubot"],
		],
	);
	// An account GitHub has not answered for yet has no login: each machine's stays.
	const unknown = mergeFeeds([
		{ machine: "m1", accounts: [account("", 0, { error: "GitHub refused the stored token" })] },
		{ machine: "m2", accounts: [account("", 0)] },
	]);
	assert.equal(unknown.length, 2);
});

test("a pull request links to the agents on its branch, on any machine, and back", () => {
	const rows = [row("m1", "w1", { widget: "acme/widget" }, { widget: "fix/flaky-test" }), row("m2", "w2", { widget: "acme/widget", gadget: "acme/gadget" }, { widget: "main", gadget: "agent/bump-parser" }), row("m2", "w3", { widget: "acme/widget" }, { widget: "retry-uploads" })];
	const flaky = item("acme/widget", 15, { head: { repo: "acme/widget", branch: "fix/flaky-test" } });
	const bump = item("acme/gadget", 3, { head: { repo: "acme/gadget", branch: "agent/bump-parser" } });
	const fork = item("acme/widget", 7, { head: { repo: "octocat/widget", branch: "retry-uploads" } });
	assert.deepEqual(agentsOf(flaky, rows).map((r) => r.workspace.id), ["w1"]);
	assert.deepEqual(agentsOf(bump, rows).map((r) => r.workspace.id), ["w2"]);
	// A fork's branch is a different repository's.
	assert.deepEqual(agentsOf(fork, rows), []);

	const feeds: Feed[] = [{ machine: "m1", account: account("octocat", 1, { mine: [bump, fork], agents: [flaky] }) }];
	assert.equal(pullOf(rows[1], feeds)?.item.number, 3);
	assert.equal(pullOf(rows[0], feeds)?.item.number, 15);
	assert.equal(pullOf(rows[2], feeds), undefined);
	// The machine's own agents' list, plus the person's PRs an agent elsewhere has checked out.
	assert.deepEqual(agentPulls(feeds[0], rows).map((i) => i.number), [15, 3]);
});

test("an item is found wherever it is listed", () => {
	const quiet: Feed = { machine: "m1", account: account("octocat", 1, { needs: [item("acme/gadget", 2, { reasons: ["review_requested"] })] }) };
	const news: Feed = { machine: "m2", account: account("hubot", 1, { needs: [item("acme/widget", 12, { reasons: ["review_requested"], fresh: true })] }) };
	assert.equal(findItem([quiet, news], "acme/widget", 12)?.feed.machine, "m2");
	assert.equal(findItem([quiet, news], "acme/widget", 99), undefined);
});

test("an agent started on a pull request is asked to do what it needs", () => {
	assert.equal(startPrompt(item("acme/widget", 7, { reasons: ["changes_requested", "checks_failing"], review: "changes_requested", checks: "fail" })), "Address the review comments on pull request #7, then fix its failing checks.");
	assert.equal(startPrompt(item("acme/widget", 7, { checks: "fail" })), "Fix the failing checks on pull request #7.");
	assert.equal(startPrompt(item("acme/widget", 7, { mergeable: "conflicting" }), "main"), "Resolve the merge conflicts of pull request #7 with main.");
	assert.equal(startPrompt(item("acme/widget", 7, { new_comments: 2 })), "Address the review comments on pull request #7.");
	assert.equal(startPrompt(item("acme/widget", 7)), "Look at pull request #7 and carry on with it.");
});


test("a list narrows by organization, repository, kind and words, all at once", () => {
	const retry = item("acme/api-server", 142, { title: "Retry failed uploads", reasons: ["changes_requested"] });
	const hang = item("acme/api-server", 151, { kind: "issue", title: "Uploads hang on slow links", reasons: ["mentioned"] });
	const thumbs = item("acme/web", 91, { title: "Cache product thumbnails", reasons: ["review_requested"] });
	const fish = item("octocat/dotfiles", 3, { title: "Use fish as the login shell", reasons: ["conflicts"] });
	const all = [retry, hang, thumbs, fish];
	const n = (f: Partial<typeof NO_FILTER>) => filterItems(all, { ...NO_FILTER, ...f }).map((i) => i.number);
	assert.deepEqual(n({}), [142, 151, 91, 3]);
	assert.deepEqual(n({ org: "acme" }), [142, 151, 91]);
	assert.deepEqual(n({ repo: "acme/web" }), [91]);
	// A review request is a pull request someone asks the person to review; a pull request is any other.
	assert.deepEqual(n({ kind: "review" }), [91]);
	assert.deepEqual(n({ kind: "pull" }), [142, 3]);
	assert.deepEqual(n({ kind: "issue" }), [151]);
	// Words match the title, the repository or the number, whatever the case.
	assert.deepEqual(n({ text: "UPLOADS" }), [142, 151]);
	assert.deepEqual(n({ text: "dotfiles" }), [3]);
	assert.deepEqual(n({ text: "#91" }), [91]);
	assert.deepEqual(n({ text: "  151 " }), [151]);
	// Every filter must hold.
	assert.deepEqual(n({ org: "acme", kind: "pull", text: "uploads" }), [142]);
	assert.deepEqual(n({ repo: "acme/web", kind: "issue" }), []);
});

test("the filters offer what the list holds, and only the kinds the list can hold", () => {
	const all = [item("acme/web", 91), item("acme/api-server", 142), item("octocat/dotfiles", 3), item("acme/web", 88)];
	const c = filterChoices(all, "needs", NO_FILTER);
	assert.deepEqual(c.orgs, ["acme", "octocat"]);
	assert.deepEqual(c.repos, ["acme/api-server", "acme/web", "octocat/dotfiles"]);
	assert.deepEqual(c.kinds, ["pull", "review", "issue"]);
	// The person's own pull requests are all pull requests: no kind to choose.
	assert.deepEqual(filterChoices(all, "mine", NO_FILTER).kinds, []);
	// A chosen organization narrows the repositories offered.
	assert.deepEqual(filterChoices(all, "needs", { ...NO_FILTER, org: "acme" }).repos, ["acme/api-server", "acme/web"]);
	// Choosing an organization keeps the chosen repository only if it is that organization's.
	const web = { ...NO_FILTER, repo: "acme/web" };
	assert.deepEqual([chooseOrg(web, "acme").repo, chooseOrg(web, "octocat").repo, chooseOrg(web, "").repo], ["acme/web", "", "acme/web"]);
	// A remembered choice the list no longer holds is still offered, so it can be seen and changed.
	const gone = filterChoices(all, "needs", { ...NO_FILTER, org: "hubot", repo: "hubot/gone" });
	assert.deepEqual([gone.orgs, gone.repos], [["acme", "hubot", "octocat"], ["hubot/gone"]]);
});

test("each list remembers its own last filter, and a broken or blocked store forgets quietly", () => {
	const kept = new Map<string, string>();
	const store = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
	assert.deepEqual(savedFilter(store, "needs"), NO_FILTER);
	const needs = { org: "acme", repo: "acme/web", kind: "review" as const, text: "thumb", mine: true };
	saveFilter(store, "needs", needs);
	saveFilter(store, "mine", { ...NO_FILTER, text: "flaky" });
	assert.deepEqual(savedFilter(store, "needs"), needs);
	assert.deepEqual(savedFilter(store, "mine"), { ...NO_FILTER, text: "flaky" });
	// Whatever else sits under the key is read as no filter, field by field.
	for (const v of ["{not json", "null", "[1]", JSON.stringify({ org: 7, kind: "draft", text: "x", mine: "yes" })]) {
		kept.set([...kept.keys()].find((k) => k.includes("needs"))!, v);
		const f = savedFilter(store, "needs");
		assert.deepEqual(f, v.includes("draft") ? { ...NO_FILTER, text: "x" } : NO_FILTER, v);
	}
	const blocked = { getItem: (): string | null => { throw new Error("blocked"); }, setItem: () => { throw new Error("blocked"); } };
	assert.deepEqual(savedFilter(blocked, "needs"), NO_FILTER);
	assert.doesNotThrow(() => saveFilter(blocked, "needs", needs));
});

test("the kind tabs count what the other filters keep, each kind on its own", () => {
	const items = [
		item("acme/web", 1, { kind: "pull" }),
		item("acme/web", 2, { kind: "pull", reasons: ["review_requested"] }),
		item("acme/api", 3, { kind: "issue" }),
		item("acme/api", 4, { kind: "pull" }),
	];
	assert.deepEqual(kindCounts(items, NO_FILTER), { all: 4, pull: 2, review: 1, issue: 1 });
	// A chosen kind does not shrink the other tabs; a repository does.
	assert.deepEqual(kindCounts(items, { ...NO_FILTER, kind: "issue" }), { all: 4, pull: 2, review: 1, issue: 1 });
	assert.deepEqual(kindCounts(items, { ...NO_FILTER, repo: "acme/web" }), { all: 2, pull: 1, review: 1, issue: 0 });
});

test("created by me keeps what one of the person's GitHub accounts opened, under the other filters too", () => {
	const own = item("acme/web", 1, { author: "Alice" });
	const work = item("acme/api", 2, { author: "alice-work", kind: "issue" });
	const theirs = item("acme/web", 3, { author: "bob", reasons: ["review_requested"] });
	const all = [own, work, theirs];
	const me = ["alice", "alice-work"];
	const n = (f: Partial<typeof NO_FILTER>, who = me) => filterItems(all, { ...NO_FILTER, ...f }, who).map((i) => i.number);
	assert.deepEqual(n({}), [1, 2, 3]);
	// Logins match whatever their case, from any of the person's accounts.
	assert.deepEqual(n({ mine: true }), [1, 2]);
	assert.deepEqual(n({ mine: true, repo: "acme/web" }), [1]);
	// With no account login known, nothing is the person's.
	assert.deepEqual(n({ mine: true }, []), []);
	assert.deepEqual(kindCounts(all, { ...NO_FILTER, mine: true }, me), { all: 2, pull: 1, review: 0, issue: 1 });
});

test("created by me is offered where it narrows: what needs the person, not their own pull requests", () => {
	const all = [item("acme/web", 1)];
	assert.equal(filterChoices(all, "needs", NO_FILTER).byMe, true);
	assert.equal(filterChoices(all, "mine", NO_FILTER).byMe, false);
	// Remembered on a list that does not offer it, it is let go.
	const kept = new Map<string, string>([["dine.gh-filter.mine", JSON.stringify({ mine: true })]]);
	const store = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
	assert.equal(savedFilter(store, "mine").mine, false);
});
