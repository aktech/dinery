// A demo control for the icon sets (icon-sets.tsx): the keys 1 to 9 and 0 pick one, as do the bar's arrows. ?icons=N
// in the address opens one; the choice is kept in this browser.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { ICON_SETS } from "./icon-sets";
import { iconsForKey, iconsFrom } from "./icon-pick";

const KEY = "dine.icons";
export const DEFAULT_ICONS = 2;

const stored = () => {
	try {
		return localStorage.getItem(KEY);
	} catch {
		return null;
	}
};

let current = iconsFrom(location.search, stored(), ICON_SETS.length, DEFAULT_ICONS);
const listeners = new Set<(n: number) => void>();

export function setIcons(n: number) {
	current = n;
	try {
		localStorage.setItem(KEY, String(n));
	} catch {
		// Private windows: the choice lasts this page only.
	}
	const u = new URL(location.href);
	if (u.searchParams.has("icons")) {
		u.searchParams.set("icons", String(n));
		history.replaceState(history.state, "", u);
	}
	for (const l of listeners) l(n);
}

/** The set drawn now (counting from 1); the caller draws again when it changes. */
export function useIcons(): number {
	const [n, set] = useState(current);
	useEffect(() => {
		listeners.add(set);
		set(current);
		return () => void listeners.delete(set);
	}, []);
	return n;
}

const typing = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));

export function IconBar() {
	const n = useIcons();
	const bar = useRef<HTMLDivElement>(null);
	useEffect(() => {
		// Capture, and mark the key used, so the gradient bar's own digit keys leave it alone.
		const on = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented || typing(e.target)) return;
			const k = iconsForKey(e.key, ICON_SETS.length);
			if (k === null) return;
			e.preventDefault();
			setIcons(k);
		};
		window.addEventListener("keydown", on, true);
		return () => window.removeEventListener("keydown", on, true);
	}, []);
	// Sits just above the gradient bar, whatever height that bar wraps to.
	useLayoutEffect(() => {
		const place = () => {
			const g = document.querySelector<HTMLElement>(".grad-bar");
			if (bar.current) bar.current.style.bottom = g ? `${innerHeight - g.getBoundingClientRect().top + 6}px` : "";
		};
		place();
		const ro = new ResizeObserver(place);
		const g = document.querySelector(".grad-bar");
		if (g) ro.observe(g);
		addEventListener("resize", place);
		return () => {
			ro.disconnect();
			removeEventListener("resize", place);
		};
	}, []);
	const set = ICON_SETS[n - 1];
	const step = (d: number) => setIcons(((n - 1 + d + ICON_SETS.length) % ICON_SETS.length) + 1);
	return (
		<div class="icon-bar" role="group" aria-label="Icon set" ref={bar}>
			<button type="button" class="icon-step" aria-label="Previous icon set" onClick={() => step(-1)}>
				‹
			</button>
			<span class="icon-name" aria-live="polite" title={set.rule}>
				<b>
					Icons {n} {set.name}
				</b>
				<span class="icon-rule">: {set.rule}</span>
			</span>
			<button type="button" class="icon-step" aria-label="Next icon set" onClick={() => step(1)}>
				›
			</button>
		</div>
	);
}
