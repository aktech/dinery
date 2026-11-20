import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_OPTIONS, badRepo, lookupName, watchRepos, cacheRepos, cachedRepos, moveActive, nextRepoList, optionMeta, ownerAvatar, chipAvatar, setOwnerPicture, recentStarts, remember, repoFor, repoListFrom, repoOptions, since, draftNames, readWord, takeAddresses, withHttps } from "./repos.ts";
import type { RepoInfo } from "./types.ts";

test("the first address that is not https://host/path is the bad one; an empty field has none", () => {
	assert.equal(badRepo(""), null);
	assert.equal(badRepo(" https://example.com/a/b  https://example.org/c/d "), null);
	assert.equal(badRepo("https://example.com/a/b example.com/a/c"), "example.com/a/c");
	assert.equal(badRepo("https://example.com"), "https://example.com");
});

test("an address typed without https:// gets it; one with another scheme or no path cannot be fixed", () => {
	assert.equal(withHttps("example.com/team/api"), "https://example.com/team/api");
	assert.equal(withHttps("http://example.com/team/api"), "https://example.com/team/api");
	assert.equal(withHttps("git@example.com:team/api.git"), null);
	assert.equal(withHttps("example.com"), null);
	assert.equal(withHttps("ssh://example.com/team/api"), null);
});

test("a project cloned from a GitHub address this device knows shows as that GitHub repository", () => {
	const known = ["https://github.com/octocat/Spoon-Knife", "https://github.com/octocat/Hello-World.git"];
	assert.deepEqual(repoFor("Hello-World", known), { label: "octocat/Hello-World", github: true });
});

test("a project from another host keeps its owner but no GitHub mark; an unknown one keeps its name", () => {
	const known = ["https://gitlab.example.com/team/api-server", "https://github.com.example.net/x/web"];
	assert.deepEqual(repoFor("api-server", known), { label: "team/api-server", github: false });
	assert.deepEqual(repoFor("web", known), { label: "x/web", github: false });
	assert.deepEqual(repoFor("docs", known), { label: "docs", github: false });
});

const list = [
	{ name: "example-org/web", private: true, fork: false, archived: false, pushed: "2025-06-01T00:00:00Z" },
	{ name: "alice/api", private: false, fork: false, archived: false, pushed: "2025-05-01T00:00:00Z" },
	{ name: "alice/Dotfiles", private: false, fork: true, archived: false, pushed: "2024-01-01T00:00:00Z" },
	{ name: "example-org/old-api", private: false, fork: false, archived: true, pushed: "" },
];
const gh = (n: string) => `https://github.com/${n}`;
const picked = (o: { url: string }[]) => o.map((x) => x.url);

const at = (iso: string) => Date.parse(iso);

test("one list, newest activity first: a push on GitHub or an agent started here, whichever is later", () => {
	// alice/Dotfiles was pushed long ago but started here last week; example-org/web was pushed since.
	const recent = [{ url: gh("alice/Dotfiles"), at: at("2025-05-15T00:00:00Z") }];
	const o = repoOptions({ repos: list, recent, query: "", chosen: [] });
	assert.deepEqual(picked(o), [gh("example-org/web"), gh("alice/Dotfiles"), gh("alice/api"), gh("example-org/old-api")]);
	assert.equal(o[1].recent, true);
	assert.equal(o[1].active, "2025-05-15T00:00:00.000Z");
	assert.equal(o[0].recent, false);
	assert.equal(o[0].active, "2025-06-01T00:00:00Z");
});

test("a recent start older than the last push leaves the repository where its push puts it", () => {
	const recent = [{ url: gh("alice/api"), at: at("2024-02-01T00:00:00Z") }];
	const o = repoOptions({ repos: list, recent, query: "", chosen: [] });
	assert.deepEqual(picked(o).slice(0, 2), [gh("example-org/web"), gh("alice/api")]);
	assert.equal(o[1].active, "2025-05-01T00:00:00Z");
});

test("typing filters on owner/name, ignoring case; every word must match", () => {
	const q = (query: string) => picked(repoOptions({ repos: list, recent: [], query, chosen: [] }));
	assert.deepEqual(q("API"), [gh("alice/api"), gh("example-org/old-api")]);
	assert.deepEqual(q("org api"), [gh("example-org/old-api")]);
	assert.deepEqual(q("dotfiles"), [gh("alice/Dotfiles")]);
	assert.deepEqual(q("nothing"), []);
});

test("a pasted GitHub address finds its repository", () => {
	const o = repoOptions({ repos: list, recent: [], query: "https://github.com/alice/api.git", chosen: [] });
	assert.deepEqual(picked(o), [gh("alice/api")]);
});

test("a repository already chosen is not offered again, and its recent chip is not either", () => {
	const o = repoOptions({ repos: list, recent: [{ url: gh("alice/api"), at: 1 }], query: "api", chosen: [gh("alice/api")] });
	assert.deepEqual(picked(o), [gh("example-org/old-api")]);
});

test("a recent address that is not in the list (another host) is still offered and carries no markers", () => {
	const other = "https://gitlab.example.com/team/tool";
	const o = repoOptions({ repos: list, recent: [{ url: other, at: at("2025-01-01T00:00:00Z") }], query: "tool", chosen: [] });
	assert.deepEqual(o, [{ url: other, name: "team/tool", private: false, fork: false, archived: false, pushed: "", recent: true, active: "2025-01-01T00:00:00.000Z", typed: false }]);
});

test("the list is capped so a long account stays usable", () => {
	const many = Array.from({ length: 300 }, (_, i) => ({ name: `alice/r${i}`, private: false, fork: false, archived: false, pushed: "" }));
	assert.equal(repoOptions({ repos: many, recent: [], query: "", chosen: [] }).length, MAX_OPTIONS);
});

test("a word in the field reads as an address, owner/name on GitHub, a plain name, or an address to fix", () => {
	assert.deepEqual(readWord("https://example.com/a/b", list), { kind: "url", url: "https://example.com/a/b" });
	// A listed owner/name takes the list's spelling; an unlisted one is still a GitHub repository.
	assert.deepEqual(readWord("Alice/API", list), { kind: "url", url: gh("alice/api") });
	assert.deepEqual(readWord("bob/new-repo", list), { kind: "url", url: gh("bob/new-repo") });
	assert.deepEqual(readWord("acme", list), { kind: "name", name: "acme" });
	assert.deepEqual(readWord("my.project", list), { kind: "name", name: "my.project" });
	assert.deepEqual(readWord("example.com/a/c", list), { kind: "bad", text: "example.com/a/c" });
	assert.deepEqual(readWord("http://example.com/a/c", list), { kind: "bad", text: "http://example.com/a/c" });
	assert.deepEqual(readWord("https://example.com", list), { kind: "bad", text: "https://example.com" });
	assert.deepEqual(readWord("owner/", list), { kind: "bad", text: "owner/" });
});

test("while typing, a plain word stays in the field as a search, even after a space; nothing is taken", () => {
	assert.deepEqual(takeAddresses("acme", list, false), { add: [], rest: "acme" });
	assert.deepEqual(takeAddresses("acme ", list, false), { add: [], rest: "acme " });
	assert.deepEqual(takeAddresses("acme web", list, false), { add: [], rest: "acme web" });
	assert.deepEqual(takeAddresses("", list, false), { add: [], rest: "" });
});

test("while typing, an address finished by a space is taken; the word still being typed is never checked", () => {
	assert.deepEqual(takeAddresses("https://example.com/a/b ", list, false), { add: ["https://example.com/a/b"], rest: "" });
	assert.deepEqual(takeAddresses("alice/api https://exa", list, false), { add: [gh("alice/api")], rest: "https://exa" });
	assert.deepEqual(takeAddresses("acme example.com/a/c ", list, false), { add: ["example.com/a/c"], rest: "acme " });
	assert.deepEqual(takeAddresses("https://exa", list, false), { add: [], rest: "https://exa" });
});

test("on Enter or leaving the field, every address is taken, a bad one too to be fixed; plain words stay", () => {
	assert.deepEqual(takeAddresses("https://exa", list, true), { add: ["https://exa"], rest: "" });
	assert.deepEqual(takeAddresses("alice/API", list, true), { add: [gh("alice/api")], rest: "" });
	assert.deepEqual(takeAddresses(" acme ", list, true), { add: [], rest: "acme" });
	assert.deepEqual(takeAddresses("acme bob/x", list, true), { add: [gh("bob/x")], rest: "acme" });
});

test("the plain words left in the field name the empty projects a start makes", () => {
	assert.deepEqual(draftNames("acme  web "), ["acme", "web"]);
	assert.deepEqual(draftNames("https://exa"), []);
	assert.deepEqual(draftNames(""), []);
});

test("the arrow keys move through the options and wrap; nothing to move through stays unselected", () => {
	assert.equal(moveActive(-1, 3, "ArrowDown"), 0);
	assert.equal(moveActive(2, 3, "ArrowDown"), 0);
	assert.equal(moveActive(0, 3, "ArrowUp"), 2);
	assert.equal(moveActive(-1, 3, "ArrowUp"), 2);
	assert.equal(moveActive(-1, 0, "ArrowDown"), -1);
});

test("a last push reads as how long ago, or nothing when there was none", () => {
	const now = Date.parse("2025-06-10T12:00:00Z");
	assert.equal(since("2025-06-10T11:59:30Z", now), "just now");
	assert.equal(since("2025-06-10T09:00:00Z", now), "3h ago");
	assert.equal(since("2025-06-07T12:00:00Z", now), "3d ago");
	assert.equal(since("2025-03-10T12:00:00Z", now), "3mo ago");
	assert.equal(since("2023-06-10T12:00:00Z", now), "2y ago");
	assert.equal(since("", now), "");
});

test("pushes within the last hour read in minutes, so busy repositories pushed minutes apart do not all say just now", () => {
	const now = Date.parse("2026-11-24T10:57:00Z");
	assert.equal(since("2026-11-24T10:56:30Z", now), "just now");
	assert.equal(since("2026-11-24T10:53:00Z", now), "4m ago");
	assert.equal(since("2026-11-24T10:22:55Z", now), "34m ago");
	assert.equal(since("2026-11-24T09:57:59Z", now), "59m ago");
	assert.equal(since("2026-11-24T09:57:00Z", now), "1h ago");
	// A push stamped slightly ahead of this device's clock.
	assert.equal(since("2026-11-24T10:58:00Z", now), "just now");
});

test("the repository list is ready, or says in plain words why the text box stays", () => {
	assert.deepEqual(repoListFrom({ result: "repos", repos: list }), { state: "ready", repos: list, loading: false });
	assert.deepEqual(repoListFrom({ result: "repos", repos: list, loading: true }), { state: "ready", repos: list, loading: true });
	const none = repoListFrom({ result: "error", message: "no GitHub credential is stored" });
	assert.deepEqual(none, { state: "off", hint: "Connect GitHub to pick from your repositories: add a github credential under Sandbox settings." });
	const refused = repoListFrom({ result: "error", message: "GitHub refused the stored token" });
	assert.equal(refused.state, "off");
	assert.match((refused as { hint: string }).hint, /GitHub refused the stored token/);
	// An older machine closes the stream on a request it cannot read.
	const older = repoListFrom(new Error("the stream closed"));
	assert.equal(older.state, "off");
	assert.match((older as { hint: string }).hint, /does not list repositories yet/);
});

// A stand-in for the browser's storage, and one that refuses every call.
function withStorage(store: Storage | null, f: () => void) {
	const g = globalThis as { localStorage?: Storage };
	const before = g.localStorage;
	Object.defineProperty(globalThis, "localStorage", { value: store, configurable: true, writable: true });
	try {
		f();
	} finally {
		Object.defineProperty(globalThis, "localStorage", { value: before, configurable: true, writable: true });
	}
}
function memoryStorage(): Storage {
	const m = new Map<string, string>();
	return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v), removeItem: (k) => void m.delete(k), clear: () => m.clear(), key: () => null, get length() { return m.size; } };
}
const throwing = new Proxy({}, { get: () => () => { throw new Error("storage is off"); } }) as Storage;

test("the last list a machine gave is kept per machine for the next visit", () => {
	withStorage(memoryStorage(), () => {
		assert.equal(cachedRepos("m-1"), null);
		cacheRepos("m-1", list);
		assert.deepEqual(cachedRepos("m-1"), list);
		assert.equal(cachedRepos("m-2"), null);
	});
	withStorage(throwing, () => {
		cacheRepos("m-1", list);
		assert.equal(cachedRepos("m-1"), null);
	});
});

test("starting an agent records when, newest first; addresses saved before times were kept read as long ago", () => {
	withStorage(memoryStorage(), () => {
		localStorage.setItem("dine.recentRepos", JSON.stringify([gh("alice/old")]));
		remember([gh("alice/api")], 5000);
		assert.deepEqual(recentStarts(), [{ url: gh("alice/api"), at: 5000 }, { url: gh("alice/old"), at: 0 }]);
		remember([gh("alice/old")], 6000);
		assert.deepEqual(recentStarts(), [{ url: gh("alice/old"), at: 6000 }, { url: gh("alice/api"), at: 5000 }]);
	});
});

test("a fresh reply replaces the shown list; a failure keeps a known list unless GitHub is no longer connected", () => {
	const known = { state: "ready" as const, repos: list, loading: true };
	const fresh = [list[1]];
	assert.deepEqual(nextRepoList(known, { result: "repos", repos: fresh, loading: false }), { state: "ready", repos: fresh, loading: false });
	assert.deepEqual(nextRepoList(known, new Error("the stream closed")), { state: "ready", repos: list, loading: false });
	assert.deepEqual(nextRepoList(known, { result: "error", message: "GitHub answered 502" }), { state: "ready", repos: list, loading: false });
	assert.equal(nextRepoList(known, { result: "error", message: "no GitHub credential is stored" }).state, "off");
	assert.equal(nextRepoList({ state: "loading" }, { result: "error", message: "GitHub answered 502" }).state, "off");
});

const renamed = { name: "acme/new-name", private: false, fork: false, archived: false, pushed: "2025-02-01T00:00:00Z" };
const before = { name: "acme/old-name", private: false, fork: false, archived: false, pushed: "2025-01-01T00:00:00Z" };

test("opening shows the cached list at once, asks GitHub afresh, and the fresh list replaces it", async () => {
	const asked: unknown[] = [];
	const replies = [
		{ result: "repos" as const, repos: [before], loading: true },
		{ result: "repos" as const, repos: [renamed], loading: false },
	];
	const shown: string[][] = [];
	await watchRepos({
		request: async (req) => (asked.push(req), replies.shift()!),
		cached: [before],
		show: (l) => shown.push(l.state === "ready" ? l.repos.map((r) => r.name) : [l.state]),
		wait: async () => true,
	});
	assert.deepEqual(asked, [{ op: "github_repos", refresh: true }, { op: "github_repos" }]);
	assert.deepEqual(shown, [["acme/old-name"], ["acme/old-name"], ["acme/new-name"]]);
});

test("a typed owner/name that is not in the list is offered anyway; one in the list is not offered twice", () => {
	const o = repoOptions({ repos: [before], recent: [], query: "acme/new-name", chosen: [] });
	assert.deepEqual(picked(o), [gh("acme/new-name")]);
	assert.equal(o[0].typed, true);
	const pasted = repoOptions({ repos: [before], recent: [], query: "https://github.com/acme/new-name", chosen: [] });
	assert.deepEqual(picked(pasted), [gh("acme/new-name")]);
	const known = repoOptions({ repos: [before], recent: [], query: "ACME/old-name", chosen: [] });
	assert.deepEqual(picked(known), [gh("acme/old-name")]);
	assert.equal(known[0].typed, false);
	// A partial word is a search, not a name.
	assert.deepEqual(picked(repoOptions({ repos: [before], recent: [], query: "acme/", chosen: [] })), [gh("acme/old-name")]);
	assert.deepEqual(picked(repoOptions({ repos: [before], recent: [], query: "old", chosen: [] })), [gh("acme/old-name")]);
});

test("the owner/name to look up on GitHub is the typed one only when the list lacks it", () => {
	assert.equal(lookupName("acme/new-name", [before]), "acme/new-name");
	assert.equal(lookupName("https://github.com/acme/new-name.git", [before]), "acme/new-name");
	assert.equal(lookupName("acme/old-name", [before]), null);
	assert.equal(lookupName("acme", [before]), null);
	assert.equal(lookupName("acme/a/b", [before]), null);
	assert.equal(lookupName("https://gitlab.example.com/acme/x", [before]), null);
});

test("a row shows when the repository was last pushed, not when this device last started an agent with it", () => {
	const now = at("2026-11-24T09:00:00Z");
	const repos = [{ name: "acme/api", private: false, fork: false, archived: false, pushed: "2026-11-21T08:30:00Z", avatar: "" }];
	// Started here five minutes ago; pushed three days ago.
	const [o] = repoOptions({ repos, recent: [{ url: gh("acme/api"), at: now - 5 * 60_000 }], query: "", chosen: [] });
	assert.equal(o.recent, true);
	assert.equal(optionMeta(o, now), "3d ago");
	const typed = repoOptions({ repos: [], recent: [], query: "octocat/new", chosen: [] })[0];
	assert.equal(optionMeta(typed, now), "not in your list");
});

test("an owner's avatar is asked of GitHub at the size shown; one from any other address is not used", () => {
	assert.equal(ownerAvatar("https://avatars.githubusercontent.com/u/1001?v=4", 40), "https://avatars.githubusercontent.com/u/1001?v=4&s=40");
	assert.equal(ownerAvatar("https://avatars.githubusercontent.com/u/1002", 40), "https://avatars.githubusercontent.com/u/1002?s=40");
	assert.equal(ownerAvatar("https://tracker.example.com/u/1", 40), null);
	assert.equal(ownerAvatar("http://avatars.githubusercontent.com/u/1", 40), null);
	assert.equal(ownerAvatar("javascript:alert(1)", 40), null);
	assert.equal(ownerAvatar("", 40), null);
	assert.equal(ownerAvatar(undefined, 40), null);
});

test("a chosen repository shows its owner's avatar: the listed one, else GitHub's by the owner's name; none off GitHub", () => {
	const repos = [{ name: "acme/api", avatar: "https://avatars.githubusercontent.com/u/1001?v=4" }] as RepoInfo[];
	assert.equal(chipAvatar(gh("acme/api"), repos, 40), "https://avatars.githubusercontent.com/u/1001?v=4&s=40");
	assert.equal(chipAvatar(gh("octo-org/tool.git"), repos, 40), "https://avatars.githubusercontent.com/octo-org?s=40");
	assert.equal(chipAvatar("https://gitlab.example.com/acme/api", repos, 40), null);
	assert.equal(chipAvatar("https://github.com/a%2Fb/x", repos, 40), null);
});

test("an owner given a picture of its own shows that, whatever the repository list says, and GitHub is not asked", () => {
	const logo = "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%2F%3E";
	setOwnerPicture("Fixture-Org", logo);
	const repos = [{ name: "fixture-org/api", avatar: "https://avatars.githubusercontent.com/u/1001?v=4" }] as RepoInfo[];
	assert.equal(chipAvatar(gh("fixture-org/api"), repos, 40), logo);
	assert.equal(chipAvatar(gh("FIXTURE-ORG/web"), [], 32), logo);
	assert.equal(chipAvatar(gh("other-org/web"), [], 32), "https://avatars.githubusercontent.com/other-org?s=32");
});
