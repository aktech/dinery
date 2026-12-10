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

/** Where a row sits in its list, in pixels from the list's corner. */
export type Spot = { x: number; y: number };

/** What one change did to a list, from where its rows sat before and after: each row that stayed and moved a
 * pixel or more (by how far it must start back, to glide to its new place), the rows that arrived, and the rows
 * that left with where they were. */
export function layoutShift(before: Map<string, Spot>, after: Map<string, Spot>): { moved: { key: string; dx: number; dy: number }[]; arrived: string[]; left: ({ key: string } & Spot)[] } {
	const moved: { key: string; dx: number; dy: number }[] = [];
	const arrived: string[] = [];
	for (const [key, b] of after) {
		const a = before.get(key);
		if (!a) arrived.push(key);
		else if (Math.abs(a.x - b.x) >= 1 || Math.abs(a.y - b.y) >= 1) moved.push({ key, dx: a.x - b.x, dy: a.y - b.y });
	}
	const left = [...before].filter(([key]) => !after.has(key)).map(([key, a]) => ({ key, ...a }));
	return { moved, arrived, left };
}

/** motion.css's --m-out, for motion played from script. */
const OUT = "cubic-bezier(0.22, 1, 0.36, 1)";

/** Where an element sits from the corner of `list` (one of its ancestors), ignoring transforms, so a row caught
 * mid-glide is measured where it will end. */
function spotIn(el: HTMLElement, list: HTMLElement): Spot {
	const from = (e: HTMLElement | null) => {
		let x = 0;
		let y = 0;
		for (; e; e = e.offsetParent as HTMLElement | null) {
			x += e.offsetLeft;
			y += e.offsetTop;
		}
		return { x, y };
	};
	const a = from(el);
	const b = from(list);
	return { x: a.x - b.x, y: a.y - b.y };
}

type Snapshot = { view: string; width: number; spots: Map<string, Spot>; rows: Map<string, { el: HTMLElement; w: number; h: number }> };

/**
 * A list whose rows move when what it shows changes under the person: a row that arrives fades up into place, a
 * row that leaves fades out where it was (a copy of it, laid over the list), and the rows that stay glide to their
 * new places instead of jumping (250 ms). Give the returned ref to the list (positioned, so a leaving row can be laid
 * over it) and `data-motion-key` to each row. `view` names what the person chose to see (filter, search,
 * arrangement): a change to it, or to the list's width, redraws without motion. `glideOnly` for a list whose rows
 * play their own arriving and leaving (toasts): the others only glide.
 */
export function useListMotion<T extends HTMLElement>(view: string, { glideOnly = false }: { glideOnly?: boolean } = {}) {
	const ref = useRef<T>(null);
	const last = useRef<Snapshot | null>(null);
	useLayoutEffect(() => {
		const list = ref.current;
		if (!list) {
			last.current = null;
			return;
		}
		const rows = new Map<string, { el: HTMLElement; w: number; h: number }>();
		for (const el of list.querySelectorAll<HTMLElement>("[data-motion-key]")) rows.set(el.dataset.motionKey!, { el, w: el.offsetWidth, h: el.offsetHeight });
		const spots = new Map([...rows].map(([k, r]) => [k, spotIn(r.el, list)]));
		const prev = last.current;
		last.current = { view, width: list.clientWidth, spots, rows };
		if (!prev || prev.view !== view || prev.width !== list.clientWidth || reducedMotion() || typeof list.animate !== "function") return;
		const shift = layoutShift(prev.spots, spots);
		for (const m of shift.moved) rows.get(m.key)!.el.animate([{ transform: `translate(${m.dx}px, ${m.dy}px)` }, { transform: "none" }], { duration: 250, easing: OUT });
		if (glideOnly) return;
		shift.arrived.forEach((k, i) => rows.get(k)!.el.animate([{ opacity: 0, transform: "translateY(6px)", filter: "blur(2px)" }, { opacity: 1, transform: "none", filter: "none" }], { duration: 250, delay: Math.min(i, 10) * 20, easing: OUT, fill: "backwards" }));
		for (const l of shift.left) fadeAway(prev.rows.get(l.key)!, list, l);
	});
	return ref;
}

/** A row that left, laid back over the list where it was, fading out (150 ms) and then gone. */
function fadeAway(row: { el: HTMLElement; w: number; h: number }, list: HTMLElement, at: Spot) {
	const el = row.el;
	if (el.isConnected) return;
	el.removeAttribute("data-motion-key");
	el.setAttribute("aria-hidden", "true");
	el.inert = true;
	Object.assign(el.style, { position: "absolute", left: `${at.x}px`, top: `${at.y}px`, width: `${row.w}px`, height: `${row.h}px`, margin: "0", pointerEvents: "none", zIndex: "0" });
	list.appendChild(el);
	el.animate([{ opacity: 1 }, { opacity: 0, transform: "scale(0.98)" }], { duration: 150, easing: OUT, fill: "forwards" }).onfinish = () => el.remove();
}

/** Plays the leaving of something its owner already took away: a copy of `el`, which cannot be used, stays on the
 * page with the class `leaving` until the animations motion.css gives it end. Call while `el` is still on the page
 * (an unmount's cleanup). Nothing is left under reduced motion. */
export function leaveCopy(el: HTMLElement) {
	if (!el.isConnected || reducedMotion() || typeof el.getAnimations !== "function") return;
	const copy = el.cloneNode(true) as HTMLElement;
	copy.inert = true;
	copy.setAttribute("aria-hidden", "true");
	copy.removeAttribute("id");
	copy.classList.add("leaving");
	document.body.appendChild(copy);
	const going = copy.getAnimations({ subtree: true }).filter((a) => a.effect?.getTiming().iterations !== Infinity);
	if (!going.length) return copy.remove();
	void Promise.all(going.map((a) => a.finished.catch(() => {}))).then(() => copy.remove());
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
