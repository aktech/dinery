import { reducedMotion } from "./motion.ts";
// Light, dark or the system's choice, remembered per device. The choice is
// applied as data-theme on <html> before first paint (theme-boot.ts) and
// again whenever it or the system's preference changes.

export type Theme = "system" | "light" | "dark";
export const THEMES: Theme[] = ["system", "light", "dark"];

const KEY = "dine.theme";
type Store = Pick<Storage, "getItem" | "setItem">;

/** This device's choice; Light (the paper) when none was made or storage is unavailable. */
export function savedTheme(store: Store): Theme {
	try {
		const t = store.getItem(KEY);
		return THEMES.includes(t as Theme) ? (t as Theme) : "light";
	} catch {
		return "light";
	}
}

export function saveTheme(theme: Theme, store: Store) {
	try {
		store.setItem(KEY, theme);
	} catch {}
}

/** The header button's next step: System, Light, Dark, then System again. */
export function nextTheme(theme: Theme): Theme {
	return THEMES[(THEMES.indexOf(theme) + 1) % THEMES.length];
}

/** What the screen shows for `theme` on a device that prefers dark or not. */
export function resolveTheme(theme: Theme, systemDark: boolean): "light" | "dark" {
	return theme === "system" ? (systemDark ? "dark" : "light") : theme;
}

/** The canvas of each theme, which the phone's status bar takes on. */
const BAR = { light: "#f3f3f4", dark: "#0e0e0e" };

type Doc = {
	documentElement: { setAttribute(k: string, v: string): void; removeAttribute(k: string): void };
	querySelectorAll(sel: string): ArrayLike<{ content: string; getAttribute(n: string): string | null }>;
	/** Where the browser has it: repaints inside a cross-fade. */
	startViewTransition?(update: () => void): unknown;
};

/** Marks <html> with a forced theme (the stylesheet's data-theme rules beat
 * prefers-color-scheme) and repaints the status bar. Each theme-color meta
 * stands for one system preference, so it takes the colour that preference
 * shows under `theme`. */
export function applyTheme(theme: Theme, doc: Doc) {
	if (theme === "system") doc.documentElement.removeAttribute("data-theme");
	else doc.documentElement.setAttribute("data-theme", theme);
	for (const m of Array.from(doc.querySelectorAll('meta[name="theme-color"]')))
		m.content = BAR[resolveTheme(theme, (m.getAttribute("media") ?? "").includes("dark"))];
}

type Media = { addEventListener(t: "change", f: () => void): void; removeEventListener(t: "change", f: () => void): void };

/** The device's theme: read, chosen, and watched. Subscribers hear every
 * change to what the screen shows, a choice here or the system switching,
 * so canvases that copy CSS colours (the terminal) can read them again. */
type StorageEvents = { addEventListener(t: "storage", f: (e: { key: string | null }) => void): void };

export function themeControl({ store, doc, media, events }: { store: Store; doc: Doc; media: Media; events?: StorageEvents }) {
	let theme = savedTheme(store);
	const fns = new Set<() => void>();
	const tell = () => fns.forEach((f) => f());
	media.addEventListener("change", tell);
	// A choice saved by another page of this site: another tab, or the landing page whose demo frames this is.
	events?.addEventListener("storage", (e) => {
		if (e.key !== KEY && e.key !== null) return;
		const t = savedTheme(store);
		if (t === theme) return;
		theme = t;
		applyTheme(t, doc);
		tell();
	});
	return {
		get: () => theme,
		set(t: Theme) {
			theme = t;
			saveTheme(t, store);
			const paint = () => {
				applyTheme(t, doc);
				tell();
			};
			if (doc.startViewTransition && !reducedMotion()) doc.startViewTransition(paint);
			else paint();
		},
		subscribe(f: () => void) {
			fns.add(f);
			return () => void fns.delete(f);
		},
	};
}

/** This browser's localStorage, touched only inside calls, so a blocked one throws where savedTheme and saveTheme catch it. */
export const deviceStore: Store = { getItem: (k) => localStorage.getItem(k), setItem: (k, v) => localStorage.setItem(k, v) };

let device: ReturnType<typeof themeControl> | undefined;

/** This browser's theme control. */
export function themes() {
	return (device ??= themeControl({
		store: deviceStore,
		doc: document,
		media: matchMedia("(prefers-color-scheme: dark)"),
		events: window,
	}));
}
