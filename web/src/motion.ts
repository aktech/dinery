// Small helpers for the motion that CSS cannot do alone. The tokens and
// every surface's keyframes live in motion.css.

import { useLayoutEffect, useRef } from "preact/hooks";

/** The CSS variables that place a sliding line under one tab of a row: its
 * left edge and its width, in pixels. */
export function sliderVars(tab: { offsetLeft: number; offsetWidth: number } | null): Record<string, string> {
	if (!tab) return { "--tab-w": "0" };
	return { "--tab-x": `${tab.offsetLeft}px`, "--tab-w": `${tab.offsetWidth}` };
}

/** A value and how many times it changed since it was first seen. */
export type Changes<T> = { value: T; n: number };

/** The count after seeing `value`: 0 the first time, one more each time it differs from the last. */
export function countChange<T>(last: Changes<T> | null, value: T): Changes<T> {
	if (!last) return { value, n: 0 };
	return last.value === value ? last : { value, n: last.n + 1 };
}

/** How many times `value` changed while this component was on screen: 0 at first, so a key or class built on
 * it plays its motion only when the value really changes, never when the screen first draws. */
export function useChanges<T>(value: T): number {
	const seen = useRef<Changes<T> | null>(null);
	seen.current = countChange(seen.current, value);
	return seen.current.n;
}

/** Whether the person asked for less motion. */
export function reducedMotion(): boolean {
	return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Keeps a tab row's sliding line under the tab marked `.on`. Give the
 * returned ref to the row; call with whatever the active tab depends on. */
export function useSlider<T extends HTMLElement>(active: unknown) {
	const ref = useRef<T>(null);
	useLayoutEffect(() => {
		const row = ref.current;
		if (!row) return;
		const place = () => {
			const vars = sliderVars(row.querySelector<HTMLElement>('[role="tab"].on'));
			for (const [k, v] of Object.entries(vars)) row.style.setProperty(k, v);
		};
		place();
		const ro = typeof ResizeObserver === "function" ? new ResizeObserver(place) : null;
		ro?.observe(row);
		return () => ro?.disconnect();
	}, [active]);
	return ref;
}

/** The CSS variables that place a hover highlight under the tab or row the
 * pointer is over, or hide it once the pointer leaves. */
export function hoverVars(tab: { offsetLeft: number; offsetWidth: number; offsetTop: number; offsetHeight: number } | null): Record<string, string> {
	if (!tab) return { "--hov-on": "0" };
	return { "--hov-x": `${tab.offsetLeft}px`, "--hov-w": `${tab.offsetWidth}px`, "--hov-y": `${tab.offsetTop}px`, "--hov-h": `${tab.offsetHeight}px`, "--hov-on": "1" };
}

/** Handlers for a row of tabs or a column of rows: the highlight follows the pointer from one to the next. */
export const hoverFollow = {
	onPointerOver: (e: PointerEvent) => {
		const row = e.currentTarget as HTMLElement;
		const tab = (e.target as HTMLElement).closest<HTMLElement>('[role="tab"], [role="radio"], .side-item');
		// Over something that is not one of them (the sidebar's logo): no highlight. The row's own gaps keep it.
		if (!tab || !row.contains(tab)) {
			if (e.target !== row) hide(row);
			return;
		}
		// Measured against the row itself, so a tab inside a sticky or scrolled part still lines up.
		const r = row.getBoundingClientRect();
		const t = tab.getBoundingClientRect();
		const at = { offsetLeft: t.left - r.left - row.clientLeft + row.scrollLeft, offsetTop: t.top - r.top - row.clientTop + row.scrollTop, offsetWidth: t.width, offsetHeight: t.height };
		for (const [k, v] of Object.entries(hoverVars(at))) row.style.setProperty(k, v);
	},
	onPointerLeave: (e: PointerEvent) => hide(e.currentTarget as HTMLElement),
	// A press that takes its row away (Back to app swaps the whole sidebar): the highlight goes with it.
	onClick: (e: MouseEvent) => {
		const row = e.currentTarget as HTMLElement;
		const tab = (e.target as HTMLElement).closest<HTMLElement>('[role="tab"], [role="radio"], .side-item');
		if (tab) requestAnimationFrame(() => !tab.isConnected && hide(row));
	},
};

function hide(row: HTMLElement) {
	for (const [k, v] of Object.entries(hoverVars(null))) row.style.setProperty(k, v);
}
