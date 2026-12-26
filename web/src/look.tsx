// The demo's design directions, shown on the real app: <html data-look="N"> switches the sheets (look.css). The keys 1
// to 3 or the bar's arrows pick one; ?look=N in the address opens one; the choice is kept in this browser. The page's
// resolved theme rides along as data-scheme, so each direction writes its dark rules once.

import { useEffect, useState } from "preact/hooks";
import { lookForKey, lookFrom } from "./look-pick";
import { pinWash } from "./grad";

export const LOOKS = [
	{ name: "Ember field", rule: "every page opens on a solid ember field with its subject drawn from real data; paper below, ink sidebar" },
	{ name: "Machine room", rule: "an isometric room of your machines, their sandboxes lit by state, calls leaving through the key gate" },
	{ name: "Prompt", rule: "flat paper and ink; every page opens on a command line with the ember cursor" },
] as const;

const KEY = "dine.look";

const stored = () => {
	try {
		return localStorage.getItem(KEY);
	} catch {
		return null;
	}
};

let current = lookFrom(location.search, stored(), LOOKS.length);
const listeners = new Set<(n: number) => void>();
const root = document.documentElement;
root.dataset.look = String(current);

/** data-theme when it is forced, else the system's. */
const dark = matchMedia("(prefers-color-scheme: dark)");
const scheme = () => {
	root.dataset.scheme = root.dataset.theme ?? (dark.matches ? "dark" : "light");
};
scheme();
dark.addEventListener("change", scheme);
new MutationObserver(scheme).observe(root, { attributes: true, attributeFilter: ["data-theme"] });

// The approved wash and grain under every direction, unless the address asks the gradient demo for another.
const asked = new URLSearchParams(location.search);
export const gradDemo = asked.has("grad") || asked.has("place");
if (!gradDemo) pinWash();

export function setLook(n: number) {
	if (n === current) return;
	current = n;
	root.dataset.look = String(n);
	try {
		localStorage.setItem(KEY, String(n));
	} catch {
		// Private windows: the choice lasts this page only.
	}
	const u = new URL(location.href);
	if (u.searchParams.has("look")) {
		u.searchParams.set("look", String(n));
		history.replaceState(history.state, "", u);
	}
	for (const l of listeners) l(n);
}

/** The direction shown now (counting from 1); the caller draws again when it changes. */
export function useLook(): number {
	const [n, set] = useState(current);
	useEffect(() => {
		listeners.add(set);
		set(current);
		return () => void listeners.delete(set);
	}, []);
	return n;
}

const typing = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));

export function LookBar() {
	const n = useLook();
	useEffect(() => {
		// Capture, and mark the key used, so the gradient demo's own digit keys leave it alone.
		const on = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented || typing(e.target)) return;
			const k = lookForKey(e.key, LOOKS.length);
			if (k === null) return;
			e.preventDefault();
			setLook(k);
		};
		window.addEventListener("keydown", on, true);
		return () => window.removeEventListener("keydown", on, true);
	}, []);
	const look = LOOKS[n - 1];
	const step = (d: number) => setLook(((n - 1 + d + LOOKS.length) % LOOKS.length) + 1);
	return (
		<div class="look-bar" role="group" aria-label="Design direction">
			<button type="button" class="look-step" aria-label="Previous direction" onClick={() => step(-1)}>
				<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
					<path d="M10 3.5 5.5 8l4.5 4.5" />
				</svg>
			</button>
			<span class="look-name" aria-live="polite" title={look.rule}>
				<b>
					{n} {look.name}
				</b>
				<span class="look-rule">: {look.rule}</span>
			</span>
			<button type="button" class="look-step" aria-label="Next direction" onClick={() => step(1)}>
				<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
					<path d="M6 3.5 10.5 8 6 12.5" />
				</svg>
			</button>
		</div>
	);
}
