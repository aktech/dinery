// A Cloudflare token connection without the screen: its end date in words,
// the zones it reaches in one short line, the permissions to give a new token,
// and the request that connects it.

import { parseTags } from "./cred-tags.ts";
import type { Reached, Request, TokenPermission, TokenProvider } from "./types.ts";

const DAY = 86400;
/** How close an end date is before it is a warning. */
export const SOON_DAYS = 7;

export interface Expiry {
	/** "neutral": far off; "soon": within SOON_DAYS; "expired": the token no longer works. */
	tone: "neutral" | "soon" | "expired";
	text: string;
}

/** A token's end date (`expires`, Unix seconds) as `now` sees it; null when it has none. `tz` only for tests. */
export function expiry(expires: number | undefined, now: number, tz?: string): Expiry | null {
	if (expires === undefined) return null;
	const left = expires - now;
	if (left <= 0) return { tone: "expired", text: "Expired" };
	if (left <= SOON_DAYS * DAY) {
		const days = Math.ceil(left / DAY);
		return { tone: "soon", text: left < DAY ? "Expires in less than a day" : `Expires in ${days === 1 ? "1 day" : `${days} days`}` };
	}
	return { tone: "neutral", text: `Expires ${new Date(expires * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", ...(tz ? { timeZone: tz } : {}) })}` };
}

/** The request that connects a pasted token: its one scope, and a label and tags only when typed. */
export function connectRequest(p: TokenProvider, form: { token: string; label: string; tags: string }): Extract<Request, { op: "token_connect" }> {
	const label = form.label.trim();
	const tags = parseTags(form.tags);
	return { op: "token_connect", provider: p.id, scope: p.default_scope, token: form.token.trim(), ...(label ? { label } : {}), ...(tags.length ? { tags } : {}) };
}

/** Cloudflare's token page lists Account permissions, then Zone; any other group follows. */
const GROUP_ORDER = ["Account", "Zone"];

/** The permissions a new token needs, by group as Cloudflare's page has them, each group's needed ones before its optional ones. */
export function permissionGroups(perms: TokenPermission[]): { group: string; items: TokenPermission[] }[] {
	const rank = (g: string) => (GROUP_ORDER.includes(g) ? GROUP_ORDER.indexOf(g) : GROUP_ORDER.length);
	const groups = [...new Set(perms.map((p) => p.group))].sort((a, b) => rank(a) - rank(b));
	return groups.map((group) => {
		const of = perms.filter((p) => p.group === group);
		return { group, items: [...of.filter((p) => !p.optional), ...of.filter((p) => p.optional)] };
	});
}

/** How many zone names a line shows before it says only how many there are. */
const ZONES_NAMED = 3;

/** The zones a token reaches in one short line: their names, or "12 zones"; null when none. */
export function zoneLine(zones: Reached[] | undefined): string | null {
	if (!zones?.length) return null;
	return zones.length > ZONES_NAMED ? `${zones.length} zones` : zones.map((z) => z.name).join(", ");
}

/**
 * Cloudflare's token page with the needed permissions and a name filled in
 * (its documented token template link): the optional ones are left for the
 * owner to add. Null when a needed permission has no key, so the plain page
 * is shown instead of one that silently drops it.
 */
export function tokenTemplate(p: TokenProvider): string | null {
	const needed = (p.permissions ?? []).filter((x) => !x.optional);
	if (!p.token_page || !needed.length || needed.some((x) => !x.key)) return null;
	const keys = needed.map((x) => ({ key: x.key, type: x.access === "Read" ? "read" : "edit" }));
	const q = new URLSearchParams({ permissionGroupKeys: JSON.stringify(keys), accountId: "*", zoneId: "all", name: "dine agents" });
	return `${p.token_page}?${q}`;
}
