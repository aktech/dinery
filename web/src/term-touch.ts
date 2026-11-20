// What a finger does in a terminal, as Termius, Blink and the iOS terminal apps do it: a tap on a link opens it, a long
// press selects the word under it (a whole address on a link), a swipe scrolls. Cells are { x: column, y: buffer row },
// both from 0.

import { findLinks } from "./term-links.ts";

export interface Cell {
	x: number;
	y: number;
}

/** One row of the terminal's buffer: whether it continues the row above (wrapped), and its cells. A wide character's
 * second cell has width 0. */
export interface LineSource {
	line(y: number): { wrapped: boolean; cells: { chars: string; width: number }[] } | undefined;
}

/** The rows `y` belongs to, joined as the program wrote them, and the cell each character of the text sits in. */
function logical(src: LineSource, y: number) {
	let top = y;
	while (top > 0 && src.line(top)?.wrapped) top--;
	let text = "";
	const at: { cell: Cell; width: number }[] = [];
	for (let row = top, l = src.line(row); l && (row === top || l.wrapped); l = src.line(++row)) {
		l.cells.forEach((c, x) => {
			if (c.width === 0) return;
			const ch = c.chars || " ";
			text += ch;
			for (let i = 0; i < ch.length; i++) at.push({ cell: { x, y: row }, width: c.width });
		});
	}
	const index = (cell: Cell) => at.findIndex((a) => a.cell.y === cell.y && cell.x >= a.cell.x && cell.x < a.cell.x + a.width);
	const endCell = (i: number): Cell => ({ x: at[i].cell.x + at[i].width - 1, y: at[i].cell.y });
	return { text, at, index, endCell };
}

/** Every web address with a cell on row `y`, with its first and last cells. */
export function linksOnRow(src: LineSource, y: number): { url: string; start: Cell; end: Cell }[] {
	const l = logical(src, y);
	return findLinks(l.text)
		.map((k) => ({ url: k.url, start: l.at[k.start].cell, end: l.endCell(k.end - 1) }))
		.filter((k) => k.start.y <= y && k.end.y >= y);
}

const before = (a: Cell, b: Cell) => a.y < b.y || (a.y === b.y && a.x < b.x);

/** The web address covering `cell`, with its first and last cells. */
export const linkAtCell = (src: LineSource, cell: Cell) => linksOnRow(src, cell.y).find((k) => !before(cell, k.start) && !before(k.end, cell)) ?? null;

const APART = /[\s()[\]{}'"`,<>│┃|]/u;

/** The word under `cell` (a whole address when it is a link), first and last cells; null on blank space. */
export function wordAtCell(src: LineSource, cell: Cell): { start: Cell; end: Cell } | null {
	const link = linkAtCell(src, cell);
	if (link) return { start: link.start, end: link.end };
	const l = logical(src, cell.y);
	const i = l.index(cell);
	if (i < 0 || APART.test(l.text[i])) return null;
	let a = i;
	let b = i;
	while (a > 0 && !APART.test(l.text[a - 1])) a--;
	while (b < l.text.length - 1 && !APART.test(l.text[b + 1])) b++;
	return { start: l.at[a].cell, end: l.endCell(b) };
}

/** The selection from cell `a` to cell `b`, both included, in either order, as xterm's select(col, row, length) takes it. */
export function span(a: Cell, b: Cell, cols: number): { col: number; row: number; length: number } {
	const [s, e] = before(b, a) ? [b, a] : [a, b];
	return { col: s.x, row: s.y, length: (e.y - s.y) * cols + e.x - s.x + 1 };
}

/** An OSC 8 hyperlink: from the cell the cursor was on when it opened to the one it was on when it closed (not included). */
export interface OscLink {
	url: string;
	start: Cell;
	end: Cell;
}

/** The OSC 8 link covering `cell`; the latest written wins. */
export function oscLinkAt(links: readonly OscLink[], cell: Cell): string | null {
	for (let i = links.length - 1; i >= 0; i--) {
		const k = links[i];
		if (!before(cell, k.start) && before(cell, k.end)) return k.url;
	}
	return null;
}

/** Tells a tap, a long press and a swipe apart: a swipe once the finger travels `slop` px; a long press once it stays
 * put for `holdMs`. */
export function touchPress({ slop = 10, holdMs = 450 } = {}) {
	let from = { x: 0, y: 0, t: 0 };
	let swiped = false;
	return {
		start(x: number, y: number, t: number) {
			from = { x, y, t };
			swiped = false;
		},
		/** Whether the touch is a swipe now. */
		move(x: number, y: number) {
			if (Math.hypot(x - from.x, y - from.y) > slop) swiped = true;
			return swiped;
		},
		held: (t: number) => !swiped && t - from.t >= holdMs,
		end(t: number): "tap" | "hold" | "swipe" {
			if (swiped) return "swipe";
			return t - from.t >= holdMs ? "hold" : "tap";
		},
	};
}
