// What a filter chip says for its current picks: everything, one or two names, or the first name and a count.

export function chipSummary<V extends string>(values: V[], options: { value: V; label: string }[], all: string): string {
	const picked = options.filter((o) => values.includes(o.value)).map((o) => o.label);
	if (picked.length === 0) return all;
	if (picked.length <= 2) return picked.join(", ");
	return `${picked[0]} +${picked.length - 1}`;
}

/** The page's side gutter on every width: a menu keeps at least this far from the window's edges. */
export const GUTTER = 16;

/** Where a chip's menu `width` wide starts: under the chip at `left`, kept the gutter in from both edges of a `viewport` wide window. */
export function menuLeft(left: number, width: number, viewport: number): number {
	return Math.max(GUTTER, Math.min(left, viewport - width - GUTTER));
}
