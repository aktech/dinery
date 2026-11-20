// Which folding groups (a provider's card on Credentials or Connectors) the
// owner left open, remembered per page on this browser. Every group starts
// closed; a storage that is blocked or holds something else keeps them closed.

type Store = Pick<Storage, "getItem" | "setItem">;

const key = (page: string) => `dine.openGroups.${page}`;

/** The groups open on `page`. */
export function openGroups(store: Store, page: string): Set<string> {
	try {
		const v: unknown = JSON.parse(store.getItem(key(page)) ?? "[]");
		if (Array.isArray(v) && v.every((x) => typeof x === "string")) return new Set(v);
	} catch {}
	return new Set();
}

/** Remembers that `group` on `page` was opened or closed. */
export function rememberGroup(store: Store, page: string, group: string, open: boolean) {
	const now = openGroups(store, page);
	if (open) now.add(group);
	else now.delete(group);
	try {
		store.setItem(key(page), JSON.stringify([...now]));
	} catch {}
}
