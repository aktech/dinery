// The demo's design directions, shown on the real app: <html data-look="N"> switches the sheets (look.css). The keys 1
// to 4 or the bar's arrows pick one; ?look=N in the address opens one; the choice is kept in this browser. Its second
// row picks the ember's shade (ember.ts) the same way: Shift and 1 to 9 or the arrows, ?ember=N; in direction 4, which
// has no orange, it picks the blue (blue.ts) instead, ?blue=N. The page's
// resolved theme rides along as data-scheme, so each direction writes its dark rules once.

import { useEffect, useState } from "preact/hooks";
import { fromSet, lookForKey, lookFrom, toSet } from "./look-pick";
import { SHADES, emberForKey, emberFrom, tokens } from "./ember";
import { BLUES, blueFrom, tokens as blueTokens } from "./blue";
import { pinWash } from "./grad";

export const LOOKS = [
	{ name: "Ember field", rule: "every page opens on a solid ember field with its subject drawn from real data; paper below, ink sidebar" },
	{ name: "Machine room", rule: "an isometric room of your machines, their sandboxes lit by state, calls leaving through the key gate" },
	{ name: "Poster", rule: "the ember to teal wash fills the window; the title set over it like a poster, cut off by paper cards" },
	{ name: "Tactile", rule: "near-black on a flat off-white, no grain; black pill actions, raised chips and keys you can press; one blue family for state and the feature card" },
] as const;

/** The direction a browser that has not chosen one opens on: the newest. */
const DEFAULT_LOOK = 4;
const KEY = "dine.look";
/** The set of directions and shades shown now. Change it with a redesign: choices kept from an older set are then
 * ignored, so every browser opens the new set on its default once. */
const SET = "tactile-inkblue-1";
const EMBER = "dine.ember";
const BLUE = "dine.blue";
/** The direction whose colour is the blue, not the ember. */
const BLUE_LOOK = 4;
/** The blue a browser that has not chosen one opens on: 11, ink blue. */
const DEFAULT_BLUE = 11;

const stored = (k: string) => {
	try {
		return fromSet(localStorage.getItem(k), SET);
	} catch {
		return null;
	}
};

const keep = (k: string, v: number) => {
	try {
		localStorage.setItem(k, toSet(v, SET));
	} catch {
		// Private windows: the choice lasts this page only.
	}
};

let current = lookFrom(location.search, stored(KEY), LOOKS.length, DEFAULT_LOOK);
let shade = emberFrom(location.search, stored(EMBER));
let blue = blueFrom(location.search, stored(BLUE), DEFAULT_BLUE);
const listeners = new Set<(n: number) => void>();
const root = document.documentElement;
root.dataset.look = String(current);

/** data-theme when it is forced, else the system's. */
const dark = matchMedia("(prefers-color-scheme: dark)");
/** The chosen shade's tokens for the page's theme, on the root, over every sheet's own. */
const paint = () => {
	const scheme = root.dataset.scheme === "dark" ? "dark" : "light";
	const t = current === BLUE_LOOK ? blueTokens(BLUES[blue - 1].hex, scheme) : tokens(SHADES[shade - 1].hex, scheme);
	for (const [k, v] of Object.entries(t)) root.style.setProperty(k, v);
	root.dataset.ember = String(shade);
};
const scheme = () => {
	root.dataset.scheme = root.dataset.theme ?? (dark.matches ? "dark" : "light");
	paint();
};
scheme();
dark.addEventListener("change", scheme);
new MutationObserver(scheme).observe(root, { attributes: true, attributeFilter: ["data-theme"] });

// The approved wash and grain under every direction, unless the address asks the gradient demo for another.
const asked = new URLSearchParams(location.search);
export const gradDemo = asked.has("grad") || asked.has("place");
if (!gradDemo) pinWash();

/** Keeps the address's own choice in step, when it made one. */
const address = (param: string, n: number) => {
	const u = new URL(location.href);
	if (!u.searchParams.has(param)) return;
	u.searchParams.set(param, String(n));
	history.replaceState(history.state, "", u);
};

export function setLook(n: number) {
	if (n === current) return;
	current = n;
	root.dataset.look = String(n);
	paint();
	keep(KEY, n);
	address("look", n);
	for (const l of listeners) l(n);
}

const shadeListeners = new Set<(n: number) => void>();

export function setEmber(n: number) {
	if (n === shade) return;
	shade = n;
	paint();
	keep(EMBER, n);
	address("ember", n);
	for (const l of shadeListeners) l(n);
}

export function setBlue(n: number) {
	if (n === blue) return;
	blue = n;
	paint();
	keep(BLUE, n);
	address("blue", n);
	for (const l of shadeListeners) l(n);
}

function useEmber(): number {
	const [n, set] = useState(shade);
	useEffect(() => {
		shadeListeners.add(set);
		set(shade);
		return () => void shadeListeners.delete(set);
	}, []);
	return n;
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
			const sh = emberForKey(e);
			if (sh !== null) {
				e.preventDefault();
				if (current === BLUE_LOOK) setBlue(Math.min(sh, BLUES.length));
				else setEmber(sh);
				return;
			}
			if (e.shiftKey) return;
			const k = lookForKey(e.key, LOOKS.length);
			if (k === null) return;
			e.preventDefault();
			setLook(k);
		};
		window.addEventListener("keydown", on, true);
		return () => window.removeEventListener("keydown", on, true);
	}, []);
	useEmber();
	const look = LOOKS[n - 1];
	// The second row: the blues in direction 4, the ember's shades in the rest.
	const [list, at, set] = n === BLUE_LOOK ? [BLUES, blue, setBlue] : [SHADES, shade, setEmber];
	const e = at;
	const sh = list[e - 1];
	const step = (d: number) => setLook(((n - 1 + d + LOOKS.length) % LOOKS.length) + 1);
	const stepShade = (d: number) => set(((e - 1 + d + list.length) % list.length) + 1);
	return (
		<div class="look-bar" role="group" aria-label="Design direction and shade">
			<div class="look-row">
				<button type="button" class="look-step" aria-label="Previous direction" onClick={() => step(-1)}>
					<Chevron back />
				</button>
				<span class="look-name" aria-live="polite" title={look.rule}>
					<b>
						{n} {look.name}
					</b>
					<span class="look-rule">: {look.rule}</span>
				</span>
				<button type="button" class="look-step" aria-label="Next direction" onClick={() => step(1)}>
					<Chevron />
				</button>
			</div>
			<div class="look-row look-shade">
				<button type="button" class="look-step" aria-label="Previous shade" onClick={() => stepShade(-1)}>
					<Chevron back />
				</button>
				<span class="look-name" aria-live="polite" title="Shift and 1 to 9 or the arrows pick a shade">
					<i class="look-swatch" aria-hidden="true" />
					{e} {sh.name}
				</span>
				<button type="button" class="look-step" aria-label="Next shade" onClick={() => stepShade(1)}>
					<Chevron />
				</button>
			</div>
		</div>
	);
}

function Chevron({ back }: { back?: boolean }) {
	return (
		<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
			<path d={back ? "M10 3.5 5.5 8l4.5 4.5" : "M6 3.5 10.5 8 6 12.5"} />
		</svg>
	);
}
