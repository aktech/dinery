// Which agents are picked for a bulk action, like a file manager: a click
// toggles one, Shift extends from the last clicked row in the order the list
// shows now, select all takes what is visible. Rows are named by `rowKey`,
// so the selection outlives re-sorting and drops agents that disappear.

export interface Selection {
	keys: ReadonlySet<string>;
	/** The last row clicked: where Shift ranges start. */
	anchor: string | null;
}

export const none: Selection = { keys: new Set(), anchor: null };

/** A row's name in the selection: its machine and agent. */
export const rowKey = (r: { machine: { id: string }; agent: { id: string } }) => `${r.machine.id}/${r.agent.id}`;

/** The rows from `a` to `b` in `order`, either way round. */
function span(order: readonly string[], a: string, b: string): string[] {
	const i = order.indexOf(a);
	const j = order.indexOf(b);
	return order.slice(Math.min(i, j), Math.max(i, j) + 1);
}

/** A click on `key`: Shift adds the range from the anchor, anything else toggles it. */
export function click(s: Selection, order: readonly string[], key: string, mods: { shift?: boolean }): Selection {
	if (mods.shift && s.anchor !== null && order.includes(s.anchor) && order.includes(key)) {
		return { keys: new Set([...s.keys, ...span(order, s.anchor, key)]), anchor: s.anchor };
	}
	const keys = new Set(s.keys);
	if (!keys.delete(key)) keys.add(key);
	return { keys, anchor: key };
}

/** Selects every row in `order`, or clears them when all already are. */
export function selectAll(s: Selection, order: readonly string[]): Selection {
	const all = tally(s, order) === "all";
	const keys = new Set(s.keys);
	for (const k of order) all ? keys.delete(k) : keys.add(k);
	return { keys, anchor: s.anchor };
}

/** How much of `order` is selected, for the select-all box. */
export function tally(s: Selection, order: readonly string[]): "none" | "some" | "all" {
	const n = order.filter((k) => s.keys.has(k)).length;
	return n === 0 ? "none" : n === order.length ? "all" : "some";
}

/** Drops rows no longer present; the same object when nothing went. */
export function prune(s: Selection, present: Iterable<string>): Selection {
	const here = new Set(present);
	const gone = [...s.keys].some((k) => !here.has(k)) || (s.anchor !== null && !here.has(s.anchor));
	if (!gone) return s;
	return { keys: new Set([...s.keys].filter((k) => here.has(k))), anchor: s.anchor !== null && here.has(s.anchor) ? s.anchor : null };
}

/** Shift+Arrow from `focus`: the selection runs from the anchor to the next row, growing or shrinking. */
export function extend(s: Selection, order: readonly string[], focus: string, by: 1 | -1): { sel: Selection; focus: string } {
	const anchor = s.anchor !== null && order.includes(s.anchor) ? s.anchor : focus;
	const i = order.indexOf(focus);
	const next = order[Math.min(order.length - 1, Math.max(0, i + by))] ?? focus;
	const keys = new Set(s.keys);
	if (anchor !== focus) for (const k of span(order, anchor, focus)) keys.delete(k);
	for (const k of span(order, anchor, next)) keys.add(k);
	return { sel: { keys, anchor }, focus: next };
}
