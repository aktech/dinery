// A credential's own name and tags as its row edits them: what the row
// shows, which tags to suggest, and what to send. The rules are the
// machine's (dine_proto::cred_label, dine_proto::cred_tags).

import type { CredInfo } from "./types.ts";

const MAX_TAGS = 16;
const MAX_TAG = 32;

/** The row's title: its own name when it has one, with what it would be called otherwise as the secondary line. */
export function shownName(c: CredInfo, fallback: string): { title: string; sub: string | null } {
	const own = c.label?.trim();
	return own ? { title: own, sub: fallback } : { title: fallback, sub: null };
}

/** The fleet's tags `have` lacks, matching `typed`: those starting with it first. At most 8. */
export function suggestions(typed: string, have: string[], all: string[]): string[] {
	const t = typed.trim().toLowerCase();
	const free = all.filter((x) => !have.includes(x));
	const starts = free.filter((x) => x.startsWith(t));
	const within = t ? free.filter((x) => !x.startsWith(t) && x.includes(t)) : [];
	return [...starts, ...within].slice(0, 8);
}

/** `have` with `typed` added, or why it cannot be. */
export function addTag(have: string[], typed: string): { tags?: string[]; error?: string } {
	const t = typed.trim().toLowerCase();
	if (!t || have.includes(t)) return { tags: have };
	if (t.length > MAX_TAG || !/^[a-z0-9_-]+$/.test(t)) return { error: `"${t}" is not a tag: one word of letters, digits, - and _, at most ${MAX_TAG} characters` };
	if (have.length >= MAX_TAGS) return { error: `A credential takes at most ${MAX_TAGS} tags` };
	return { tags: [...have, t] };
}

/** What to send: the name (null clears it) and the tags, each only when changed. */
export function changes(c: CredInfo, name: string, tags: string[]): { label?: string | null; tags?: string[] } {
	const out: { label?: string | null; tags?: string[] } = {};
	const was = c.label?.trim() || null;
	const now = name.trim() || null;
	if (was !== now) out.label = now;
	if ((c.tags ?? []).join(",") !== tags.join(",")) out.tags = tags;
	return out;
}
