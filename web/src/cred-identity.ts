// Which account a stored credential is, in words: "GitHub · @octocat",
// "Claude · alice@example.com". The machine finds this out with the real
// value; the app only gets the answer. The dine name stays as a second line.

import { ago } from "./changes-view.ts";
import { CRED_PRESETS } from "./cred-presets.ts";
import { capabilityLine } from "./connectors-view.ts";
import { expiry } from "./cloudflare-view.ts";
import { shortScope } from "./agent-defs.ts";
import { kubeHost, kubeLimits } from "./kube-view.ts";
import { cloudAccount, cloudLimits, cloudTitle, masked } from "./cloud-view.ts";
import { dbTarget } from "./db-view.ts";
import type { CredIdentity, CredInfo } from "./types.ts";

export type CredState = "ok" | "invalid" | "error" | "unchecked" | "pending";

export interface CredLabel {
	/** "GitHub · @octocat", "Claude · claude-work"; the dine name when nothing is known yet. */
	title: string;
	/** What it is called under its service's name: the name its owner gave it, else the account, else the dine name. */
	who: string;
	/** "token ending …9xZb": tells apart tokens of no known account, for its details only. */
	ending: string | null;
	/** The account alone ("@octocat"), null when none is known. */
	account: string | null;
	/** The dine name and the account, those the title does not show. */
	sub: string;
	/** The account's picture, a data: URL. */
	avatar: string | null;
	state: CredState;
	/** What is wrong, and when it was checked; null when all is well. */
	note: string | null;
}

const SERVICE: Record<CredIdentity["kind"], string> = {
	github: "GitHub",
	claude: "Claude",
	anthropic_key: "Anthropic API",
	key: "",
};

/** The service's name for a plain key: its preset's, without "API key"/"token", else the dine name. */
function keyService(c: CredInfo): string {
	const p = Object.values(CRED_PRESETS).find((x) => x.env === c.env);
	return p ? p.label.replace(/ \(.*\)$/, "").replace(/ (API key|token)$/i, "") : c.name;
}

/** The preset a credential of `c`'s variable is first stored under, by its own name ("claude"). */
const presetKey = (c: CredInfo) => Object.entries(CRED_PRESETS).find(([, p]) => p.env === c.env)?.[0];

/** How a credential reads: its own name (`label`) when its person gave it one, else its account. */
export function credLabel(c: CredInfo, now = Date.now() / 1000): CredLabel {
	const l = accountLabel(c, now);
	const own = c.label?.trim();
	return own ? { ...l, title: own } : l;
}

/** Whether a credential wants the person: its service refused it, or its sign-in failed. */
export function needsAttention(c: CredInfo, now = Date.now() / 1000): boolean {
	return credLabel(c, now).state === "invalid" || !!c.oauth?.error;
}

function accountLabel(c: CredInfo, now: number): CredLabel {
	const conn = c.connection;
	if (conn) {
		const end = expiry(conn.expires, now);
		const again = "Make a new token and connect it in Settings > Connectors";
		return {
			title: conn.label,
			who: conn.account,
			ending: null,
			account: conn.account,
			sub: [conn.named ? conn.access : null, c.name].filter(Boolean).join(" · "),
			avatar: conn.avatar ?? null,
			state: conn.needs_reconnect || end?.tone === "expired" ? "invalid" : "ok",
			note: conn.needs_reconnect
				? "Its provider no longer accepts it (revoked or expired). Reconnect it in Settings > Connectors."
				: end?.tone === "expired"
					? `Its token expired. ${again}.`
					: end?.tone === "soon"
						? `Its token ${end.text.toLowerCase()}. ${again} before then.`
						: null,
		};
	}
	const plain = { who: c.name, ending: null };
	if (c.kube) return { ...plain, title: `Kubernetes ${c.kube.context}`, account: null, sub: c.name, avatar: null, state: "ok", note: null };
	if (c.ssh) return { ...plain, title: `SSH key ${c.ssh.label || c.name}`, account: null, sub: c.name, avatar: null, state: "ok", note: null };
	if (c.cloud) return { ...plain, title: cloudTitle(c.cloud, c.name), account: null, sub: cloudWhere(c.cloud), avatar: null, state: "ok", note: null };
	const id = c.identity;
	// A Google sign-in kept from before Connectors: its dine name is generated, so it is called by its service.
	if (!id && c.oauth) return { ...plain, title: "Google sign-in", account: null, sub: c.name, avatar: null, state: c.oauth.refused ? "invalid" : "ok", note: c.oauth.error ?? null };
	if (!id) {
		const service = keyService(c);
		return { ...plain, title: service, account: null, sub: service === c.name ? c.hosts.join(", ") : c.name, avatar: null, state: "pending", note: null };
	}
	const service = SERVICE[id.kind] || keyService(c);
	const ending = id.ending ? `${id.kind === "claude" || id.kind === "github" ? "token" : "key"} ending …${id.ending}` : null;
	const person = id.kind === "github" && id.login ? `@${id.login}` : null;
	const account = person ?? id.org ?? null;
	// A name other than its service's own is one its owner gave it, and says which one it is best.
	const named = c.name !== presetKey(c);
	const who = named ? c.name : (account ?? c.name);
	const title = (named || account) && who !== service ? `${service} · ${who}` : service;
	const sub = [c.name, account].filter((x) => x && x !== who).join(" · ");
	const when = `checked ${ago(id.checked, now)}`;
	const note =
		id.status === "invalid"
			? `Invalid or expired: ${service || "the service"} refused it, ${when}.`
			: id.status === "error"
				? `Could not check, ${when}: ${(id.error ?? "no answer").replace(/^[^:]*: /, "")}`
				: id.kind === "claude"
					? "Anthropic offers no way to look up which account a claude setup-token belongs to, so the token's last characters tell it apart."
					: null;
	return { title, who, ending, account, sub, avatar: id.avatar ?? null, state: id.status, note };
}

/** The account behind a cloud credential, for its second line: "Account 123456789012", "Key …MPLE", "Project demo". */
function cloudWhere(s: NonNullable<CredInfo["cloud"]>): string {
	const a = cloudAccount(s);
	if (s.provider === "aws") return a.startsWith("key ") ? `Key ${a.slice(4)}` : `Account ${a}`;
	if (s.provider === "gcp") return `Project ${a}`;
	return `${s.subscription_id ? "Subscription" : "Tenant"} ${masked(a)}`;
}

/** Credentials that are the same account as another one: each one's id (else name) to the other's name. */
export function sameAccounts(creds: CredInfo[]): Map<string, string> {
	const key = (c: CredInfo) => {
		const id = c.identity;
		const who = id?.kind === "github" ? id.login : undefined;
		return who ? `${id!.kind}:${who.toLowerCase()}` : null;
	};
	const out = new Map<string, string>();
	for (const c of creds) {
		const k = key(c);
		const other = k && creds.find((o) => o !== c && key(o) === k);
		if (other) out.set(c.id || c.name, other.name);
	}
	return out;
}

/** What a credential reference (an id or dine name, as a definition or grant keeps it) reads as. */
export function credTitle(ref: string, creds: CredInfo[]): string {
	const c = creds.find((x) => x.id === ref) ?? creds.find((x) => x.name === ref);
	return c ? credLabel(c).title : ref;
}

/** A credential's service alone, "GitHub" for "GitHub · @octocat", for a line that lists several. */
export function credService(c: CredInfo): string {
	return credLabel(c).title.split(" · ")[0];
}

/** Which account a credential is, in one line, for those an agent may hold several of; null for the rest. */
export function credWhat(c: CredInfo): string | null {
	if (c.connection) return [c.connection.account, c.connection.access].filter(Boolean).join(" · ");
	const cloud = c.cloud;
	if (cloud?.provider === "aws") return cloud.role_arn && !cloudAccount(cloud).startsWith("key ") ? `AWS account ${cloudAccount(cloud)}` : `Access key ${masked(cloud.access_key_id)}`;
	if (cloud?.provider === "gcp") return `Project ${cloud.project_id} · ${cloud.client_email}`;
	if (cloud?.provider === "azure") return cloud.subscription_id ? `Subscription ${cloud.subscription_id}` : `Tenant ${cloud.tenant_id}`;
	if (c.kube) return `Context ${c.kube.context} · ${kubeHost(c.kube.server)}`;
	if (c.db) return dbTarget(c.db);
	if (c.ssh) return c.ssh.hosts.join(", ") || "No hosts yet";
	return null;
}

/** What a credential lets a sandbox reach, in one short line. */
export function credScope(c: CredInfo): string {
	if (c.connection) return capabilityLine(c.connection);
	if (c.oauth) return `Google OAuth: ${c.oauth.scopes.map(shortScope).join(", ")}`;
	if (c.kube) return kubeLimits(c.kube);
	if (c.ssh) return c.ssh.hosts.join(", ") || "No hosts yet";
	if (c.cloud) return cloudLimits(c.cloud);
	return c.hosts.join(", ");
}

/** Where a credential is used: an SSH key's login hosts, else the hosts its real value goes to. */
export function credHosts(c: Pick<CredInfo, "hosts" | "ssh">): string[] {
	return c.ssh ? c.ssh.hosts : c.hosts;
}
