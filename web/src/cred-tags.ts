// A credential's tags ("work", "finance"): typed by its person, kept with it on
// the control plane (dine_proto::cred_tags is the rule), shown as chips and
// used to filter the Credentials page and by the command bar.

import type { CredInfo } from "./types.ts";

/** "Work, finance work" as the machine keeps it: lowercase words, each once, in order. */
export function parseTags(text: string): string[] {
	return [...new Set(text.split(/[\s,]+/).map((t) => t.trim().toLowerCase()).filter(Boolean))];
}

/** Every tag on these credentials, once, in order. */
export function allTags(creds: CredInfo[]): string[] {
	return [...new Set(creds.flatMap((c) => c.tags ?? []))].sort();
}

/** The credentials with `tag`, or all of them when no tag is picked. */
export function withTag(creds: CredInfo[], tag: string | null): CredInfo[] {
	return tag ? creds.filter((c) => c.tags?.includes(tag)) : creds;
}

/** How many tag colours there are: --tag-1-bg/--tag-1-ink to --tag-8-*, light and dark, in styles.css. */
export const TAG_HUES = 8;

/** A tag's colour, 1 to TAG_HUES, from its name alone (FNV-1a), so a tag looks the same everywhere. */
export function tagHue(tag: string): number {
	let h = 0x811c9dc5;
	for (let i = 0; i < tag.length; i++) h = Math.imul(h ^ tag.charCodeAt(i), 0x01000193);
	return ((h >>> 0) % TAG_HUES) + 1;
}
