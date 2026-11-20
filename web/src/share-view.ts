// Sharing a skill, the agent profile, a workflow or a schedule: who has it
// and with what access. The Share dialog (share.tsx) shows and edits this.

import type { ProfileChange, ProfileShare, Role, ShareItem, ShareWith } from "./types.ts";

/** Everyone listed, in a share. */
export const EVERYONE = "*";

export type Access = "none" | "use" | "edit";

/** The people one may share with: everyone listed but oneself. */
export function others(users: Readonly<Record<string, Role>> | undefined, me: string | null): string[] {
	return Object.keys(users ?? {})
		.filter((e) => e !== me)
		.sort();
}

/** What `who` may do with it now. */
export function accessOf(list: readonly ShareWith[], who: string): Access {
	const w = list.find((x) => x.who === who);
	return !w ? "none" : w.edit ? "edit" : "use";
}

/** `list` with `who` given `access`; everyone else as they were. */
export function setAccess(list: readonly ShareWith[], who: string, access: Access): ShareWith[] {
	const rest = list.filter((x) => x.who !== who);
	if (access === "none") return rest;
	const i = list.findIndex((x) => x.who === who);
	const entry = { who, edit: access === "edit" };
	if (i < 0) return [...rest, entry];
	return [...list.slice(0, i), entry, ...list.slice(i + 1)];
}

/** Who has it, in a few words. */
export function shareLine(list: readonly ShareWith[]): string {
	if (list.length === 0) return "Only you";
	if (list.some((x) => x.who === EVERYONE)) return "Everyone";
	const [first, ...rest] = list;
	return rest.length === 0 ? first.who : `${first.who} and ${rest.length} more`;
}

/** A profile share as a list: one access for all it names. */
export function fromProfileShare(s: ProfileShare): ShareWith[] {
	return s.with.map((who) => ({ who, edit: s.edit }));
}

/** A list as a profile share: any edit makes it editable for all. */
export function toProfileShare(list: readonly ShareWith[]): { with: string[]; edit: boolean } {
	return { with: list.map((x) => x.who), edit: list.some((x) => x.edit) };
}

/** Who skill `name` is shared with, from the person's own shares. */
export function skillShared(shares: readonly ProfileShare[] | undefined, name: string): ShareWith[] {
	const s = (shares ?? []).find((x) => x.item.kind === "skill" && x.item.name === name);
	return s ? fromProfileShare(s) : [];
}

/** Who the whole profile is shared with. */
export function profileShared(shares: readonly ProfileShare[] | undefined): ShareWith[] {
	const s = (shares ?? []).find((x) => x.item.kind === "profile");
	return s ? fromProfileShare(s) : [];
}

/** The key an item is picked by in a selection. */
export function itemKey(i: ShareItem): string {
	return i.kind === "profile" ? "profile:" : i.kind === "skill" ? `skill:${i.name}` : `file:${i.path}`;
}

export function itemOf(key: string): ShareItem {
	const [kind, rest] = [key.slice(0, key.indexOf(":")), key.slice(key.indexOf(":") + 1)];
	return kind === "skill" ? { kind: "skill", name: rest } : kind === "file" ? { kind: "file", path: rest } : { kind: "profile" };
}

/** Who `item` is shared with, from the person's own shares. */
export function itemShared(shares: readonly ProfileShare[] | undefined, item: ShareItem): ShareWith[] {
	const s = (shares ?? []).find((x) => itemKey(x.item) === itemKey(item));
	return s ? fromProfileShare(s) : [];
}

/** One change per picked item: shared with `v`, or no longer shared. */
export function shareChanges(keys: readonly string[], v: readonly ShareWith[]): ProfileChange[] {
	return keys.map((k) => {
		const item = itemOf(k);
		return v.length === 0 ? { change: "unshare", item } : { change: "share", item, ...toProfileShare(v) };
	});
}

/** Where shared `path` went, when not where it was: null when it is at its own path. */
export function placedLine(path: string, at: string | null): string | null {
	if (at === path) return null;
	if (at === null) return `Not in your sandboxes: you have your own ~/${path}`;
	// A skill is known by its folder, anything else by its file name.
	const name = path.includes("/skills/") ? path.split("/skills/")[1].split("/")[0] : path.split("/").at(-1);
	return `As ~/${at}: you have your own ${name}`;
}
