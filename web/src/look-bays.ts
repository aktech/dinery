// What the directions' pictures draw (look-art.tsx): each machine as one bay holding one sandbox per agent, and how
// many agents are in each state. Pure, so the pictures follow the real list.

import type { Bucket } from "./route.ts";

export interface Cell {
	key: string;
	b: Bucket;
}

export interface Bay {
	id: string;
	name: string;
	cells: Cell[];
}

type Named = { id: string; name: string };

/** The fleet's machines in their order, each holding its agents in the list's order; a machine with none stays, empty. */
export function bays(items: { key: string; machine: Named; b: Bucket }[], machines: Named[]): Bay[] {
	const out = new Map<string, Bay>(machines.map((m) => [m.id, { id: m.id, name: m.name, cells: [] }]));
	for (const it of items) {
		let bay = out.get(it.machine.id);
		if (!bay) out.set(it.machine.id, (bay = { id: it.machine.id, name: it.machine.name, cells: [] }));
		bay.cells.push({ key: it.key, b: it.b });
	}
	return [...out.values()];
}

const ORDER: Bucket[] = ["needs", "working", "idle", "stopped"];

/** How many agents are in each state, in the list's order of states. */
export function tally(cells: { b: Bucket }[]): [Bucket, number][] {
	return ORDER.map((b) => [b, cells.filter((c) => c.b === b).length]);
}

/** A cell's width and the gap after it, and the room the "+N" takes, in px (look.css .tx-cells). */
export const CELL = 8;
export const CELL_GAP = 4;
export const MORE = 32;

/** A machine's cells on one line of `width` px: all of them when they fit, else as many as fit beside a "+N" for the
 * rest. The ones that need you come first, so they are never the ones left out. */
export function fitCells(cells: Cell[], width: number): { shown: Cell[]; more: number } {
	const sorted = [...cells].sort((a, b) => ORDER.indexOf(a.b) - ORDER.indexOf(b.b));
	const fit = (w: number) => Math.max(0, Math.floor((w + CELL_GAP) / (CELL + CELL_GAP)));
	if (sorted.length <= fit(width)) return { shown: sorted, more: 0 };
	const n = Math.min(sorted.length, fit(width - MORE));
	return { shown: sorted.slice(0, n), more: sorted.length - n };
}
