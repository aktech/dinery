// What a key does in a segmented control: the index of the segment it moves to and chooses, or null.

import { moveTo, type MoveKey } from "./combobox-view.ts";

const KEYS: Record<string, MoveKey> = { ArrowRight: "ArrowDown", ArrowDown: "ArrowDown", ArrowLeft: "ArrowUp", ArrowUp: "ArrowUp", Home: "Home", End: "End" };

/** Arrows step to the next segment that can be chosen, wrapping; Home and End go to the ends. */
export function segmentKey(options: { disabled?: boolean }[], at: number, key: string): number | null {
	const k = KEYS[key];
	if (!k) return null;
	const i = moveTo(options, at, k);
	return i < 0 ? null : i;
}
