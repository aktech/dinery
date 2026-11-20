// Where the full-text tip (full-text.tsx) opens beside the clipped text it shows in full.

import { placement } from "./combobox-view.ts";

const GUTTER = 16;
const WIDE = 480;
const TALL = 320;

/** Under the text when it fits, else above; lined up with the text's left
 * edge but kept 16px inside the window, at most 480px wide and 320px tall. */
export function tipPlacement(anchor: { left: number; top: number; bottom: number }, viewport: { width: number; height: number }): { left: number; top?: number; bottom?: number; width: number; maxHeight: number } {
	const width = Math.min(WIDE, viewport.width - 2 * GUTTER);
	const left = Math.max(GUTTER, Math.min(anchor.left, viewport.width - GUTTER - width));
	const v = placement(anchor, viewport.height, TALL);
	return v.above ? { left, bottom: viewport.height - anchor.top + 4, width, maxHeight: v.maxHeight } : { left, top: anchor.bottom + 4, width, maxHeight: v.maxHeight };
}
