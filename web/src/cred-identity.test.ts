import { test } from "node:test";
import assert from "node:assert/strict";
import { credHosts, credLabel, credService, credScope, credTitle, credWhat, needsAttention, sameAccounts } from "./cred-identity.ts";
import type { CredInfo } from "./types.ts";

const NOW = 1_800_000_000;
const gh = (identity?: CredInfo["identity"], name = "github"): CredInfo => ({ name, env: "GH_TOKEN", hosts: ["github.com", "api.github.com"], identity });
const claude = (identity?: CredInfo["identity"], name = "claude"): CredInfo => ({ name, env: "CLAUDE_CODE_OAUTH_TOKEN", hosts: ["api.anthropic.com"], identity });
const PIC = "data:image/png;base64,iVBORw0KGgo=";

test("an SSH key is named by its label, and reaches the hosts it logs in to", () => {
	const key: CredInfo = { name: "lab-server", env: "SSH_AUTH_SOCK", hosts: [], ssh: { label: "Lab server", public: "ssh-ed25519 AAAA", fingerprint: "SHA256:abc", hosts: ["lab.example.com", "git@git.example.org"], known_hosts: [] } };
	const l = credLabel(key, NOW);
	assert.equal(l.title, "SSH key Lab server");
	assert.equal(l.sub, "lab-server");
	assert.equal(l.state, "ok");
	assert.equal(credScope(key), "lab.example.com, git@git.example.org");
	assert.deepEqual(credHosts(key), ["lab.example.com", "git@git.example.org"]);
	assert.equal(credScope({ ...key, ssh: { ...key.ssh!, hosts: [] } }), "No hosts yet");
	assert.equal(credTitle("lab-server", [key]), "SSH key Lab server");
});

test("a GitHub credential is named by its account, with its picture; the dine name is secondary", () => {
	const l = credLabel(gh({ kind: "github", status: "ok", checked: NOW - 60, login: "octocat", name: "The Octocat", avatar: PIC, ending: "1234" }), NOW);
	assert.equal(l.title, "GitHub · @octocat");
	assert.equal(l.account, "@octocat");
	assert.equal(l.avatar, PIC);
	assert.equal(l.state, "ok");
	assert.match(l.sub, /^github/);
});

test("a Claude setup-token says plainly that its account cannot be looked up, and is not called a failure", () => {
	const l = credLabel(claude({ kind: "claude", status: "unchecked", checked: NOW, ending: "ggAA" }), NOW);
	assert.equal(l.title, "Claude");
	assert.equal(l.ending, "token ending …ggAA");
	assert.equal(l.state, "unchecked");
	assert.match(l.note ?? "", /no way to look up which account a claude setup-token belongs to/i);
	assert.doesNotMatch(l.note ?? "", /could not check/i);
});

test("a credential its owner named is called by that name; the token's ending is kept for its details", () => {
	const named = credLabel(claude({ kind: "claude", status: "unchecked", checked: NOW, ending: "9xZb" }, "claude-work"), NOW);
	assert.equal(named.who, "claude-work");
	assert.equal(named.title, "Claude · claude-work");
	assert.equal(named.ending, "token ending …9xZb");
	for (const text of [named.who, named.title, named.sub]) assert.doesNotMatch(text, /ending/);
	// The one under the service's own name is called by that name, and its title is the service alone.
	const plain = credLabel(claude({ kind: "claude", status: "unchecked", checked: NOW, ending: "Q2aa" }), NOW);
	assert.equal(plain.who, "claude");
	assert.equal(plain.title, "Claude");
	// A named key of a known service, likewise.
	const key = credLabel({ name: "grafana-ops", env: "GRAFANA_CLOUD_API_KEY", hosts: ["grafana.com"], identity: { kind: "key", status: "unchecked", checked: NOW, ending: "0fRt" } }, NOW);
	assert.equal(key.who, "grafana-ops");
	assert.equal(key.ending, "key ending …0fRt");
});

test("an account the service names comes first unless its owner named the credential", () => {
	const plain = credLabel(gh({ kind: "github", status: "ok", checked: NOW, login: "octocat", ending: "1234" }), NOW);
	assert.equal(plain.who, "@octocat");
	const named = credLabel(gh({ kind: "github", status: "ok", checked: NOW, login: "octocat", ending: "1234" }, "github-work"), NOW);
	assert.equal(named.who, "github-work");
	assert.equal(named.account, "@octocat");
	assert.equal(named.title, "GitHub · github-work");
});

test("when the service names no person, the organization says which one it is, the key's ending kept for its details", () => {
	const key = credLabel({ name: "openai", env: "OPENAI_API_KEY", hosts: ["api.openai.com"], identity: { kind: "key", status: "unchecked", checked: NOW, ending: "abcd" } }, NOW);
	assert.equal(key.title, "OpenAI");
	assert.equal(key.ending, "key ending …abcd");
	assert.equal(key.state, "unchecked");
	const api = credLabel({ name: "anthropic", env: "ANTHROPIC_API_KEY", hosts: ["api.anthropic.com"], identity: { kind: "anthropic_key", status: "ok", checked: NOW, org: "Example Org", ending: "0000" } }, NOW);
	assert.equal(api.title, "Anthropic API · Example Org");
	assert.equal(api.ending, "key ending …0000");
});

test("a refused credential says so, with when it was checked, and keeps the account it was", () => {
	const l = credLabel(gh({ kind: "github", status: "invalid", checked: NOW - 7200, login: "octocat", error: "GitHub refused the token: it is wrong, revoked or expired" }), NOW);
	assert.equal(l.state, "invalid");
	assert.equal(l.title, "GitHub · @octocat");
	assert.match(l.note ?? "", /invalid or expired/i);
	assert.match(l.note ?? "", /checked 2 h ago/);
});

test("a check that got no answer is not called invalid", () => {
	const l = credLabel(gh({ kind: "github", status: "error", checked: NOW - 30, login: "octocat", error: "GitHub did not answer: it could not be reached" }), NOW);
	assert.equal(l.state, "error");
	assert.doesNotMatch(l.note ?? "", /invalid/i);
	assert.match(l.note ?? "", /could not be reached/);
});

test("one not checked yet (or from an older machine) is called by its service, its dine name second", () => {
	const l = credLabel(gh(undefined), NOW);
	assert.equal(l.title, "GitHub");
	assert.equal(l.sub, "github");
	// A key of no known service keeps the name its person gave it.
	assert.equal(credLabel({ name: "wiki-read", env: "WIKI_KEY", hosts: ["api.example.com"] }, NOW).title, "wiki-read");
	assert.equal(l.account, null);
	assert.equal(l.avatar, null);
});

test("two credentials of the same account are pointed out, each naming the other", () => {
	const same = sameAccounts([
		gh({ kind: "github", status: "ok", checked: NOW, login: "octocat" }, "github"),
		gh({ kind: "github", status: "ok", checked: NOW, login: "OctoCat" }, "github-work"),
		gh({ kind: "github", status: "ok", checked: NOW, login: "hubot" }, "github-2"),
	]);
	assert.deepEqual([...same.entries()], [
		["github", "github-work"],
		["github-work", "github"],
	]);
});

test("a connection is named for its account and access, and says when it must be reconnected", () => {
	const conn = {
		provider: "google",
		account: "alice@example.com",
		label: "Google · alice@example.com · Gmail read-only",
		scopes: ["gmail.readonly"],
		capabilities: [{ service: "Gmail", read_only: true }],
		needs_reconnect: false,
	};
	const c = { name: "google-1a2b3c4d", env: "GOOGLE_WORKSPACE_CLI_TOKEN", hosts: ["gmail.googleapis.com"], oauth: { scopes: [], expires: 0 }, connection: conn };
	const l = credLabel(c);
	assert.equal(l.title, "Google · alice@example.com · Gmail read-only");
	assert.equal(l.account, "alice@example.com");
	assert.equal(l.state, "ok");
	const gone = credLabel({ ...c, connection: { ...conn, needs_reconnect: true } });
	assert.equal(gone.state, "invalid");
	assert.match(gone.note ?? "", /Reconnect it in Settings > Connectors/);
});

test("a token connection says when its token is about to stop working, and is invalid once it has", () => {
	const conn = { provider: "cloudflare", account: "API token", label: "Cloudflare · Deploys", scopes: ["token"], capabilities: [{ service: "Cloudflare", read_only: false }], needs_reconnect: false };
	const c = (expires?: number): CredInfo => ({ name: "cloudflare-deploys", env: "CLOUDFLARE_API_TOKEN", hosts: ["api.cloudflare.com"], connection: { ...conn, expires } });
	assert.deepEqual([credLabel(c(), NOW).state, credLabel(c(), NOW).note], ["ok", null]);
	assert.deepEqual([credLabel(c(NOW + 30 * 86400), NOW).state, credLabel(c(NOW + 30 * 86400), NOW).note], ["ok", null]);
	const soon = credLabel(c(NOW + 3 * 86400), NOW);
	assert.equal(soon.state, "ok");
	assert.match(soon.note ?? "", /expires in 3 days/);
	assert.match(soon.note ?? "", /Settings > Connectors/);
	const gone = credLabel(c(NOW - 60), NOW);
	assert.equal(gone.state, "invalid");
	assert.match(gone.note ?? "", /expired/);
});

test("two Google accounts read apart by their email, a named one too", () => {
	const conn = (account: string, named?: string) => ({
		name: `google-${account.split("@")[0]}`,
		env: "GOOGLE_WORKSPACE_CLI_TOKEN",
		hosts: ["gmail.googleapis.com"],
		connection: { provider: "google", account, label: `Google · ${account} · ${named ?? "Gmail read-only"}`, named, access: "Gmail read-only", scopes: ["gmail.readonly"], capabilities: [{ service: "Gmail", read_only: true }], needs_reconnect: false, avatar: "data:image/png;base64,iVBORw0KGgo=" },
	});
	const a = credLabel(conn("alice@example.com"));
	const b = credLabel(conn("bob@example.org", "Work mail"));
	assert.equal(a.account, "alice@example.com");
	assert.equal(b.title, "Google · bob@example.org · Work mail");
	assert.equal(b.account, "bob@example.org");
	assert.equal(a.avatar, "data:image/png;base64,iVBORw0KGgo=");
	assert.match(b.sub, /Gmail read-only/);
});

test("a Google sign-in with no connection and no check yet is called Google, not by its generated id", () => {
	const c: CredInfo = { name: "google-22ed8b1f", env: "GOOGLE_WORKSPACE_CLI_TOKEN", hosts: ["www.googleapis.com"], oauth: { scopes: ["https://www.googleapis.com/auth/gmail.readonly"], expires: 0, refused: false } };
	const l = credLabel(c, NOW);
	assert.equal(l.title, "Google sign-in");
	assert.equal(l.sub, "google-22ed8b1f");
});

test("a reference to a credential reads as its account; only an unknown one keeps its id", () => {
	const creds = [gh({ kind: "github", status: "ok", checked: NOW, login: "octocat" }, "github"), claude({ kind: "claude", status: "unchecked", checked: NOW, ending: "abcd" }, "claude")];
	assert.equal(credTitle("github", creds), "GitHub · @octocat");
	assert.equal(credTitle("claude", creds), "Claude");
	assert.equal(credTitle("gone", creds), "gone");
});

test("a credential's short scope line: a connection's services, a Google sign-in's scopes, else the hosts it reaches", () => {
	assert.equal(credScope(gh()), "github.com, api.github.com");
	const g: CredInfo = { name: "g", env: "X", hosts: ["www.googleapis.com"], oauth: { scopes: ["https://www.googleapis.com/auth/gmail.readonly", "openid"], expires: 0, refused: false } };
	assert.equal(credScope(g), "Google OAuth: gmail.readonly, openid");
});

test("a cluster is named by its context, and what it allows is its namespaces and access", () => {
	const c: CredInfo = { name: "kube-prod", env: "KUBECONFIG", hosts: [], kube: { context: "prod", server: "https://k.example.com", auth: "token", namespaces: ["web"], read_only: true } };
	const l = credLabel(c, NOW);
	assert.equal(l.title, "Kubernetes prod");
	assert.equal(l.sub, "kube-prod");
	assert.equal(l.state, "ok");
	assert.equal(credScope(c), "Namespace web · Read-only");
});

test("a cloud account is named by its provider and the name its person gave it, and what it allows is its limits", () => {
	const c: CredInfo = { name: "acme-prod", env: "AWS_ACCESS_KEY_ID", hosts: [], cloud: { provider: "aws", access_key_id: "AKIAEXAMPLEEXAMPLE", role_arn: "arn:aws:iam::123456789012:role/agents", services: ["s3"], regions: [] } };
	const l = credLabel(c, NOW);
	assert.equal(l.title, "AWS acme-prod");
	assert.equal(l.sub, "Account 123456789012");
	assert.equal(l.state, "ok");
	assert.equal(credScope(c), "Service s3 · Any region");
});

test("what a credential is, in one line: the account, AWS account, GCP project, Azure subscription, cluster, database or SSH hosts", async () => {
	const { credWhat } = await import("./cred-identity.ts");
	const conn = { provider: "google", account: "alice@example.com", label: "Google · alice@example.com · Work mail", named: "Work mail", access: "Gmail read-only", scopes: [], capabilities: [], needs_reconnect: false };
	assert.equal(credWhat({ name: "google-a", env: "GOOGLE_WORKSPACE_CLI_TOKEN", hosts: [], connection: conn }), "alice@example.com · Gmail read-only");
	assert.equal(credWhat({ name: "aws-a", env: "AWS_ACCESS_KEY_ID", hosts: [], cloud: { provider: "aws", access_key_id: "AKIAEXAMPLE", role_arn: "arn:aws:iam::123456789012:role/agents", services: [], regions: [] } }), "AWS account 123456789012");
	assert.equal(credWhat({ name: "aws-k", env: "AWS_ACCESS_KEY_ID", hosts: [], cloud: { provider: "aws", access_key_id: "AKIAEXAMPLE", services: [], regions: [] } }), "Access key …MPLE");
	assert.equal(credWhat({ name: "gcp-a", env: "GOOGLE_CLOUD_PROJECT", hosts: [], cloud: { provider: "gcp", project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com", scopes: [] } }), "Project demo-project · agents@demo-project.iam.gserviceaccount.com");
	assert.equal(credWhat({ name: "az", env: "AZURE_CLIENT_ID", hosts: [], cloud: { provider: "azure", tenant_id: "t-1", client_id: "c-1", subscription_id: "s-1", resources: [] } }), "Subscription s-1");
	assert.equal(credWhat({ name: "az", env: "AZURE_CLIENT_ID", hosts: [], cloud: { provider: "azure", tenant_id: "t-1", client_id: "c-1", resources: [] } }), "Tenant t-1");
	assert.equal(credWhat({ name: "kube-lab", env: "KUBECONFIG", hosts: [], kube: { context: "lab", server: "https://k8s.example.com:6443", auth: "token", namespaces: [], read_only: true } }), "Context lab · k8s.example.com:6443");
	const db = { engine: "postgres", host: "db.example.com", port: 5432, database: "billing", user: "reader", network: "wg-ops", sslmode: "verify-full" } as CredInfo["db"];
	assert.equal(credWhat({ name: "billing", env: "DATABASE_URL", hosts: [], db }), "reader@db.example.com:5432/billing");
	assert.equal(credWhat({ name: "lab-server", env: "SSH_AUTH_SOCK", hosts: [], ssh: { label: "Lab server", public: "", fingerprint: "", hosts: ["lab.example.com"], known_hosts: [] } }), "lab.example.com");
	assert.equal(credWhat(gh()), null);
});

test("a credential's short name is its service, without the account", () => {
	const key: CredInfo = { name: "lab-server", env: "SSH_AUTH_SOCK", hosts: [], ssh: { label: "Lab server", public: "ssh-ed25519 AAAA", fingerprint: "SHA256:abc", hosts: [], known_hosts: [] } };
	assert.equal(credService(gh({ kind: "github", status: "ok", checked: NOW, login: "octocat" })), "GitHub");
	assert.equal(credService(claude({ kind: "claude", status: "unchecked", checked: NOW, ending: "Q2aa" })), "Claude");
	assert.equal(credService(key), "SSH key Lab server");
});

test("no label, line or title of a credential shows a full access key id, client id or SSH fingerprint", () => {
	const leaks = /(AKIA|ASIA)[A-Z0-9]{16}|11111111-2222-3333-4444-555555555555|SHA256:[A-Za-z0-9+/]{20,}/;
	const creds: CredInfo[] = [
		{ name: "acme-dev", env: "AWS_ACCESS_KEY_ID", hosts: [], tags: ["work"], cloud: { provider: "aws", access_key_id: "AKIAIOSFODNN7EXAMPLE", services: [], regions: [] } },
		{ name: "acme-tmp", env: "AWS_ACCESS_KEY_ID", hosts: [], cloud: { provider: "aws", access_key_id: "ASIAIOSFODNN7EXAMPLE", services: [], regions: [] } },
		{ name: "azure-prod", env: "AZURE_CLIENT_ID", hosts: [], cloud: { provider: "azure", tenant_id: "t-1", client_id: "11111111-2222-3333-4444-555555555555", resources: [] } },
		{ name: "lab-server", env: "SSH_AUTH_SOCK", hosts: [], ssh: { label: "", public: "ssh-ed25519 AAAA", fingerprint: "SHA256:Ff8sJq3cU0kQ9mXbVv2r7pL1aZy6NwTn4oHdE5gRtIc", hosts: ["lab.example.com"], known_hosts: [] } },
	];
	for (const c of creds) {
		const l = credLabel(c, NOW);
		for (const text of [l.title, l.sub, l.account ?? "", credWhat(c) ?? "", credScope(c), credTitle(c.name, creds)]) assert.doesNotMatch(text, leaks, `${c.name}: ${text}`);
		assert.match(l.title, new RegExp(c.name));
	}
});

test("a name of its person's own titles a credential everywhere", () => {
	const aws = { name: "aws-111122223333", env: "", hosts: [], cloud: { provider: "aws", access_key_id: "AKIAEXAMPLE", services: [], regions: [] } } as CredInfo;
	assert.notEqual(credLabel(aws).title, "aws-personal");
	assert.equal(credLabel({ ...aws, label: "aws-personal" }).title, "aws-personal");
	const conn = { name: "google-alice", env: "", hosts: [], label: "Work mail", connection: { provider: "google", account: "alice@example.com", label: "Google · alice@example.com", access: "Gmail read-only", scopes: [], capabilities: [], needs_reconnect: false } } as unknown as CredInfo;
	assert.equal(credLabel(conn).title, "Work mail");
});

test("a credential needs attention when its service refused it or its sign-in failed, not when it is fine or unchecked", () => {
	const ok = gh({ kind: "github", status: "ok", checked: NOW - 60, login: "octocat" });
	const refused = gh({ kind: "github", status: "invalid", checked: NOW - 60, login: "octocat", error: "GitHub refused the token" });
	const unchecked = gh();
	const signIn: CredInfo = { name: "google", env: "GOOGLE_TOKEN", hosts: [], oauth: { error: "The sign-in expired" } as CredInfo["oauth"] };
	assert.equal(needsAttention(ok, NOW), false);
	assert.equal(needsAttention(unchecked, NOW), false);
	assert.equal(needsAttention(refused, NOW), true);
	assert.equal(needsAttention(signIn, NOW), true);
});
