// The side dock's width on a desk: dragged by its left edge, remembered per device.

/** The part of Storage this needs, so tests can pass a plain object. */
export interface KV {
	getItem(k: string): string | null;
	setItem(k: string, v: string): void;
}

const KEY = "dine.dock.width";
export const DOCK_MIN = 300;
export const DOCK_DEFAULT = 420;
const STEP = 24;

/** Within the narrowest usable panel and 60% of the window. */
export function clampDockWidth(w: number, viewport: number): number {
	const max = Math.max(DOCK_MIN, Math.floor(viewport * 0.6));
	return Math.min(max, Math.max(DOCK_MIN, Math.round(w)));
}

/** The dock sits on the right, so dragging its edge left makes it wider. */
export function dragDockWidth(startWidth: number, startX: number, x: number, viewport: number): number {
	return clampDockWidth(startWidth + (startX - x), viewport);
}

/** Arrow keys on the edge: left widens, right narrows. */
export function nudgeDockWidth(w: number, key: string, viewport: number): number {
	return clampDockWidth(key === "ArrowLeft" ? w + STEP : key === "ArrowRight" ? w - STEP : w, viewport);
}

export function loadDockWidth(store: KV | null, viewport: number): number {
	try {
		const n = Number(store?.getItem(KEY));
		return Number.isFinite(n) && n > 0 ? clampDockWidth(n, viewport) : DOCK_DEFAULT;
	} catch {
		return DOCK_DEFAULT;
	}
}

export function saveDockWidth(store: KV | null, w: number): void {
	try {
		store?.setItem(KEY, String(Math.round(w)));
	} catch {}
}
