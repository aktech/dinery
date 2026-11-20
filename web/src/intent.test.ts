import { test } from "node:test";
import assert from "node:assert/strict";
import { catalogOf, connectorHosts, isInstruction, knownFor, proposalOf, reachLabel, relevantRepos, REPO_CANDIDATES, withAsk, type Known } from "./intent.ts";
import type { CredInfo } from "./types";
import recorded from "../../crates/dine/tests/fixtures/propose-local-reply.json" with { type: "json" };

const google = (id: string, account: string, access: string): CredInfo =>
	({
		name: id,
		id,
		env: "GOOGLE_WORKSPACE_CLI_TOKEN",
		hosts: ["gmail.googleapis.com"],
		headers: ["Authorization"],
		added: 1,
		connection: { provider: "google", account, label: `Google · ${account} · ${access}`, access, scopes: ["gmail.readonly"], capabilities: [], needs_reconnect: false },
	}) as unknown as CredInfo;

const known: Known = {
	machines: [
		{ id: "m1", name: "atlas" },
		{ id: "m2", name: "pico" },
	],
	repos: ["https://github.com/example/app"],
	agents: ["claude", "pi", "codex"],
	creds: [{ name: "claude", env: "CLAUDE_CODE_OAUTH_TOKEN", hosts: ["api.anthropic.com"] } as CredInfo, google("google-alice", "alice@example.com", "Gmail read-only")],
	workflows: [{ id: "inbox-triage", name: "Inbox triage" }],
	pages: [{ id: "schedules", name: "Schedules" }],
	browserProfiles: ["Work"],
};

const action = (over: Record<string, unknown> = {}) => ({
	kind: "start_agent",
	prompt: "Triage my inbox",
	repos: [],
	agent: null,
	model: null,
	credentials: null,
	network: { kind: "unspecified", hosts: [], connector: null },
	machine: null,
	delegate: null,
	workflow: null,
	page: null,
	...over,
});

test("the inbox sentence becomes a filled form: Google-only network and only the Google account", () => {
	const p = proposalOf(action({ credentials: ["google-alice"], network: { kind: "connector", hosts: [], connector: "google" } }), known);
	assert.equal(p.kind, "start_agent");
	assert.deepEqual(p.fill.credentials, ["google-alice"]);
	assert.deepEqual(p.fill.network, { allowlist: true, allow: connectorHosts("google"), deny: [] });
	assert.deepEqual(p.dropped, []);
	assert.equal(reachLabel(p.fill.network!), "Google APIs only");
});

test("the Google hosts are the ones the Google connector reaches", () => {
	assert.deepEqual(connectorHosts("google"), ["docs.googleapis.com", "gmail.googleapis.com", "www.googleapis.com"]);
});

test("a credential, repo, machine, agent or workflow that does not exist is dropped and said", () => {
	const p = proposalOf(action({ credentials: ["google-alice", "google-mallory"], repos: ["https://github.com/example/app", "example/ghost"], machine: "mars", agent: "skynet", workflow: "nope" }), known);
	assert.deepEqual(p.fill.credentials, ["google-alice"]);
	assert.deepEqual(p.fill.repos, ["https://github.com/example/app"]);
	assert.equal(p.fill.machine, undefined);
	assert.equal(p.fill.agent, undefined);
	assert.equal(p.fill.from, undefined);
	assert.deepEqual([...p.dropped].sort(), ["agent skynet", "credential google-mallory", "machine mars", "repository example/ghost", "workflow nope"]);
});

test("a machine is named by its name and filled by its id", () => {
	assert.equal(proposalOf(action({ machine: "pico", agent: "pi", delegate: true }), known).fill.machine, "m2");
	assert.equal(proposalOf(action({ agent: "pi" }), known).fill.agent, "pi");
	assert.equal(proposalOf(action({ delegate: true }), known).fill.delegate, 1);
});

test("what was not said stays empty, so the form keeps its own defaults", () => {
	const f = proposalOf(action(), known).fill;
	assert.equal(f.credentials, undefined);
	assert.equal(f.network, undefined);
	assert.equal(f.machine, undefined);
	assert.equal(f.agent, undefined);
	assert.equal(f.delegate, undefined);
	assert.deepEqual(f.repos, []);
});

test("access limited to accounts that all do not exist gives none, never the defaults", () => {
	assert.deepEqual(proposalOf(action({ credentials: ["google-mallory"] }), known).fill.credentials, []);
});

test("an unknown connector or a bad host is dropped; listed hosts make an allowlist", () => {
	const a = proposalOf(action({ network: { kind: "connector", hosts: [], connector: "dropbox" } }), known);
	assert.equal(a.fill.network, undefined);
	assert.deepEqual(a.dropped, ["connector dropbox"]);
	const b = proposalOf(action({ network: { kind: "only", hosts: ["example.com", "not a host"], connector: null } }), known);
	assert.deepEqual(b.fill.network, { allowlist: true, allow: ["example.com"], deny: [] });
	assert.deepEqual(b.dropped, ["host not a host"]);
	assert.deepEqual(proposalOf(action({ network: { kind: "none", hosts: [], connector: null } }), known).fill.network, { allowlist: true, allow: [], deny: [] });
});

test("a model asked for is kept to be shown, since the form has no model field", () => {
	assert.equal(proposalOf(action({ model: "opus" }), known).model, "opus");
});

test("a workflow start fills the workflow; a page opens only a page that exists", () => {
	const w = proposalOf(action({ kind: "start_workflow", workflow: "inbox-triage" }), known);
	assert.equal(w.kind, "start_workflow");
	assert.equal(w.fill.from, "inbox-triage");
	assert.equal(proposalOf(action({ kind: "open_page", page: "schedules" }), known).page, "schedules");
	const bad = proposalOf(action({ kind: "open_page", page: "secrets" }), known);
	assert.equal(bad.kind, "none");
	assert.equal(proposalOf(action({ kind: "start_workflow", workflow: "nope" }), known).kind, "none");
});

test("an answer that is not an action is no action", () => {
	assert.equal(proposalOf(null, known).kind, "none");
	assert.equal(proposalOf({ kind: "rm -rf" }, known).kind, "none");
	assert.equal(proposalOf({ kind: "start_agent", repos: "x", credentials: 3 }, known).kind, "start_agent");
});

test("an SSH key is described to the model by its label and the hosts it logs in to", () => {
	const key = { name: "lab-server", env: "SSH_AUTH_SOCK", hosts: [], ssh: { label: "Lab server", public: "ssh-ed25519 AAAA", fingerprint: "SHA256:x", hosts: ["lab.example.com", "10.0.0.0/24"], known_hosts: [] } } as CredInfo;
	const c = catalogOf({ ...known, creds: [key] });
	assert.deepEqual(c.credentials, ["lab-server: SSH key Lab server, reaches lab.example.com, 10.0.0.0/24"]);
});

test("the model is sent ids with what each is", () => {
	const c = catalogOf(known);
	assert.deepEqual(c.machines, ["atlas", "pico"]);
	assert.ok(c.credentials.some((x) => x.startsWith("google-alice: Google · alice@example.com · Gmail read-only")));
	assert.ok(c.connectors.some((x) => x.startsWith("google: Google APIs")));
	assert.deepEqual(c.workflows, ["inbox-triage: Inbox triage"]);
	assert.deepEqual(c.pages, ["schedules: Schedules"]);
});

test("a sentence is an instruction; a page name is a search", () => {
	assert.equal(isInstruction("start a new agent to triage my inbox", 0), true);
	assert.equal(isInstruction("schedules", 1), false);
	assert.equal(isInstruction("new agent", 1), false);
	assert.equal(isInstruction("triage inbox", 0), true);
	assert.equal(isInstruction("x", 0), false);
});

test("a fleet with 1000+ repositories sends only the ones the sentence is about, small enough to send", () => {
	const repos = Array.from({ length: 1500 }, (_, i) => `https://github.com/example-org/service-${i}-${"x".repeat(20)}`);
	repos.push("https://github.com/example-org/inbox-tools", "https://github.com/example-org/mail-sorter");
	const big: Known = { ...known, repos };
	const c = catalogOf(big, "start a new agent to triage my inbox in inbox-tools");
	assert.ok(c.repos.length <= REPO_CANDIDATES, `${c.repos.length} repositories sent`);
	assert.equal(c.repos[0], "https://github.com/example-org/inbox-tools");
	assert.ok(!c.repos.includes("https://github.com/example-org/mail-sorter"));
	// dined refuses a catalog over 64 KiB (intent::MAX_CATALOG).
	assert.ok(JSON.stringify(c).length < 64 * 1024, `${JSON.stringify(c).length} bytes`);
	// Every name still counts when the answer is checked.
	assert.deepEqual(proposalOf(action({ repos: ["example-org/service-7-" + "x".repeat(20)] }), big).fill.repos, [`https://github.com/example-org/service-7-${"x".repeat(20)}`]);
});

test("words of the sentence pick repositories by their name, not by common words", () => {
	const repos = ["https://github.com/example/app", "https://github.com/example/new", "https://github.com/example/agent-tools", "https://github.com/example/docs"];
	assert.deepEqual(relevantRepos(repos, "start a new agent to fix the docs"), ["https://github.com/example/docs"]);
	assert.deepEqual(relevantRepos(repos, "triage my inbox"), []);
	assert.deepEqual(relevantRepos(repos, "fix example/app"), ["https://github.com/example/app"]);
});

test("a pull request link in the sentence picks its repository first", () => {
	const repos = Array.from({ length: 40 }, (_, i) => `https://github.com/example-org/widget-${i}`);
	repos.push("https://github.com/example-org/widget");
	assert.equal(relevantRepos(repos, "review https://github.com/example-org/widget/pull/12")[0], "https://github.com/example-org/widget");
	assert.equal(relevantRepos(repos, "look at github.com/Example-Org/widget.git please")[0], "https://github.com/example-org/widget");
});

test("a repository linked in the sentence is offered and kept even when it is not one of the person's", () => {
	const text = "review https://github.com/other-org/lib/pull/7 and say what breaks";
	const k = knownFor(known, text);
	assert.ok(catalogOf(k, text).repos.includes("https://github.com/other-org/lib"));
	assert.deepEqual(proposalOf(action({ repos: ["https://github.com/other-org/lib"] }), k).fill.repos, ["https://github.com/other-org/lib"]);
	assert.deepEqual(proposalOf(action({ repos: ["other-org/lib"] }), k).fill.repos, ["https://github.com/other-org/lib"]);
	// Only what the sentence links: another unknown repository is still dropped.
	assert.deepEqual(proposalOf(action({ repos: ["other-org/secret"] }), k).dropped, ["repository other-org/secret"]);
	// Linked twice, or already the person's: listed once.
	assert.equal(knownFor(known, "fix https://github.com/example/app and https://github.com/example/app/issues/3").repos.filter((r) => r === "https://github.com/example/app").length, 1);
});

test("an instruction preselects Set it up, even when an agent's prompt has the same words", () => {
	const agent = { key: "agent:m1/a", label: "Add pagination to every list endpoint" };
	const stop = { key: "stop:a", label: "Stop it", danger: true };
	const ask = { key: "ask", label: "" };
	assert.deepEqual(withAsk([agent, stop], "add pagination to every list endpoint", ask).map((h) => h.key), ["ask", "agent:m1/a", "stop:a"]);
	assert.deepEqual(withAsk([agent], "pagination", ask).map((h) => h.key), ["agent:m1/a"]);
});

test("a local model's real reply to an inbox agent on Google only fills in New agent", () => {
	const p = proposalOf(JSON.parse(recorded.choices[0].message.content), known);
	assert.equal(p.kind, "start_agent");
	assert.deepEqual(p.fill.credentials, ["google-alice"]);
	assert.deepEqual(p.fill.network, { allowlist: true, allow: connectorHosts("google"), deny: [] });
	assert.equal(reachLabel(p.fill.network!), "Google APIs only");
	assert.deepEqual(p.dropped, []);
});

test("Chrome profiles are filled only when they are the person's, and listed for the model", () => {
	const p = proposalOf({ kind: "start_agent", prompt: "check my reviews", browser_profiles: ["Work"] }, known);
	assert.deepEqual(p.fill.browser_profiles, ["Work"]);
	const gone = proposalOf({ kind: "start_agent", prompt: "x", browser_profiles: ["Work", "Personal"] }, known);
	assert.deepEqual(gone.fill.browser_profiles, ["Work"]);
	assert.deepEqual(gone.dropped, ["Chrome profile Personal"]);
	assert.equal(proposalOf({ kind: "start_agent", prompt: "x", browser_profiles: [] }, known).fill.browser_profiles, undefined);
	assert.deepEqual(catalogOf(known).browser_profiles, ["Work"]);
});

test("the command bar is told each credential's tags, so a tag picks the credentials", () => {
	const c = catalogOf({ ...known, creds: [{ ...google("google-alice", "alice@example.com", "Gmail read-only"), tags: ["work", "finance"] }, known.creds[0]] });
	assert.match(c.credentials[0], /^google-alice: .*, tags: work, finance, reaches /);
	assert.doesNotMatch(c.credentials[1], /tags:/);
});
