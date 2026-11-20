// How terminals draw text: the font, its size, the line height and whether
// ligatures join. The choice is the person's, kept in the fleet's profile so
// it follows them to every device, and cached here so a terminal opens in it
// before any machine answers. A device may override it for itself.

export type FontId = "cascadia-code" | "fira-code" | "jetbrains-mono" | "source-code-pro" | "ibm-plex-mono" | "system";

export interface TermType {
	font: FontId;
	/** CSS pixels, 10 to 24. */
	size: number;
	/** Percent of the font's line, 100 to 200. */
	line_height_pct: number;
	ligatures: boolean;
}

export interface FontInfo {
	id: FontId;
	label: string;
	/** The @font-face family the app bundles; null for the device's own. */
	family: string | null;
	/** Whether the font has programming ligatures at all. */
	ligatures: boolean;
}

export const FONTS: FontInfo[] = [
	{ id: "cascadia-code", label: "Cascadia Code", family: "Cascadia Code", ligatures: true },
	{ id: "fira-code", label: "Fira Code", family: "Fira Code", ligatures: true },
	{ id: "jetbrains-mono", label: "JetBrains Mono", family: "JetBrains Mono", ligatures: true },
	{ id: "source-code-pro", label: "Source Code Pro", family: "Source Code Pro", ligatures: false },
	{ id: "ibm-plex-mono", label: "IBM Plex Mono", family: "IBM Plex Mono", ligatures: false },
	{ id: "system", label: "System monospace", family: null, ligatures: false },
];

export const SIZE = { min: 10, max: 24 };
export const LINE_HEIGHT = { min: 100, max: 200, step: 5 };

/** Fira Code, the app's own code font, at 14 px with rows touching. */
export const DEFAULT_TYPE: TermType = { font: "fira-code", size: 14, line_height_pct: 100, ligatures: true };

const SYSTEM = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'DejaVu Sans Mono', monospace";

export const fontInfo = (id: FontId) => FONTS.find((f) => f.id === id) ?? FONTS[0];

/** The CSS font-family for `id`. Cascadia's box drawing comes from its own
 * bold cut (see styles.css), whose glyphs reach the cell edges. */
export function fontStack(id: FontId): string {
	const f = fontInfo(id);
	if (!f.family) return SYSTEM;
	return `${id === "cascadia-code" ? "'Cascadia Box', " : ""}'${f.family}', ${SYSTEM}`;
}

/** Text that makes the browser fetch every subset a terminal draws first:
 * letters, the ligature pairs and box drawing. */
export const SAMPLE = "a=>─│╭";

/** The faces to load before measuring: the regular and bold weights. */
export function fontFaces(id: FontId): string[] {
	const f = fontInfo(id);
	if (!f.family) return [];
	const faces = [`400 16px '${f.family}'`, `600 16px '${f.family}'`];
	return id === "cascadia-code" ? [...faces, "16px 'Cascadia Box'"] : faces;
}

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));
const num = (x: unknown, fallback: number, lo: number, hi: number) => (typeof x === "number" && Number.isFinite(x) ? clamp(Math.round(x), lo, hi) : fallback);

/** A choice from untrusted JSON (the server, storage): null when it is not one at all. */
export function readType(x: unknown): TermType | null {
	if (!x || typeof x !== "object") return null;
	const o = x as Record<string, unknown>;
	return {
		font: FONTS.some((f) => f.id === o.font) ? (o.font as FontId) : DEFAULT_TYPE.font,
		size: num(o.size, DEFAULT_TYPE.size, SIZE.min, SIZE.max),
		line_height_pct: num(o.line_height_pct, DEFAULT_TYPE.line_height_pct, LINE_HEIGHT.min, LINE_HEIGHT.max),
		ligatures: typeof o.ligatures === "boolean" ? o.ligatures : DEFAULT_TYPE.ligatures,
	};
}

export const sameType = (a: TermType | null, b: TermType | null) => JSON.stringify(a) === JSON.stringify(b);

/** The font size nearest `size` whose cells are a whole number of pixels
 * wide, given the font's advance in em: box drawing glyphs then meet on
 * whole pixels instead of overlapping their anti-aliased edges. */
export function cellFontSize(size: number, advance: number): number {
	if (!(advance > 0)) return size;
	const cell = Math.max(1, Math.round(size * advance));
	return cell / advance;
}

/** The largest font size whose whole-pixel cells fit at least `cols` columns in `width` pixels, for a phone, where the
 * account's size would wrap an agent's lines; never under the smallest size. Null when the advance is unknown. */
export function fitSize(width: number, advance: number, cols: number): number | null {
	if (!(advance > 0) || !(width > 0)) return null;
	return Math.max(SIZE.min, Math.floor(width / cols) / advance);
}

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const ACCOUNT = "dine.terminal";
const DEVICE = "dine.terminal.device";

function load(store: Store, key: string): TermType | null {
	try {
		const raw = store.getItem(key);
		return raw ? readType(JSON.parse(raw)) : null;
	} catch {
		return null;
	}
}

function keep(store: Store, key: string, t: TermType | null) {
	try {
		if (t) store.setItem(key, JSON.stringify(t));
		else store.removeItem(key);
	} catch {}
}

/** The terminal typography in effect on this device: its own override, else
 * the account's (cached from the profile), else the default. */
export function typeControl(store: Store) {
	let account = load(store, ACCOUNT);
	let device = load(store, DEVICE);
	/** A change made here this session is newer than any copy the server sends. */
	let changed = false;
	/** The most this screen takes (fitSize), on a phone. */
	let fit: number | null = null;
	const fns = new Set<() => void>();
	const tell = () => fns.forEach((f) => f());
	const auto = (): TermType => {
		const a = account ?? DEFAULT_TYPE;
		return fit !== null && fit < a.size ? { ...a, size: fit } : a;
	};
	return {
		get: (): TermType => device ?? auto(),
		account: (): TermType => account ?? DEFAULT_TYPE,
		/** What this device draws with no choice of its own: the account's, shrunk to the phone's fit. */
		auto,
		setFit(size: number | null) {
			if (size === fit) return;
			fit = size;
			tell();
		},
		device: () => device,
		setAccount(t: TermType) {
			changed = true;
			account = t;
			keep(store, ACCOUNT, t);
			tell();
		},
		setDevice(t: TermType | null) {
			device = t;
			keep(store, DEVICE, t);
			tell();
		},
		/** The profile's copy, read when a machine answers. */
		adopt(x: unknown) {
			if (changed) return;
			const t = readType(x);
			if (sameType(t, account)) return;
			account = t;
			keep(store, ACCOUNT, t);
			tell();
		},
		/** Reads storage again: another tab of this browser changed it. */
		reload() {
			const a = load(store, ACCOUNT);
			const d = load(store, DEVICE);
			if (sameType(a, account) && sameType(d, device)) return;
			account = a;
			device = d;
			tell();
		},
		subscribe(f: () => void) {
			fns.add(f);
			return () => void fns.delete(f);
		},
	};
}

export type TypeControl = ReturnType<typeof typeControl>;

/** Sets this device's text size, keeping the rest of what it draws with; a
 * choice that comes out the same as what it draws without one is no device choice. */
function setDeviceSize(c: TypeControl, size: number) {
	const next = { ...c.get(), size: clamp(Math.round(size), SIZE.min, SIZE.max) };
	c.setDevice(sameType(next, c.auto()) ? null : next);
}

/** Makes this device's terminal text `delta` pixels larger (or smaller). */
export const stepSize = (c: TypeControl, delta: number) => setDeviceSize(c, c.get().size + delta);

/** Puts this device's terminal text back to the size it has with no choice of its own. */
export function resetSize(c: TypeControl) {
	const d = c.device();
	c.setDevice(d && !sameType({ ...d, size: c.auto().size }, c.auto()) ? { ...d, size: c.auto().size } : null);
}

interface Browser {
	/** Resolves once these faces are ready (document.fonts.load). */
	load(faces: string[]): Promise<unknown>;
	/** The advance of one cell of `stack`, in em. */
	advance(stack: string): number;
	ligatures(on: boolean): void;
	/** Fits the grid to its box again and tells the agent its new size. */
	refit(): void;
}

/** Applies a choice to one terminal. xterm measures a glyph to size its
 * grid, so the font loads first; a choice made while an earlier one still
 * loads replaces it. */
export function typeApplier(term: { options: { fontFamily?: string; fontSize?: number; lineHeight?: number } }, b: Browser) {
	let latest = 0;
	return async (t: TermType) => {
		const me = ++latest;
		await b.load(fontFaces(t.font)).catch(() => {});
		if (me !== latest) return;
		const stack = fontStack(t.font);
		term.options.fontFamily = stack;
		term.options.fontSize = cellFontSize(t.size, b.advance(stack));
		term.options.lineHeight = t.line_height_pct / 100;
		b.ligatures(t.ligatures);
		b.refit();
	};
}

/** The advance of `stack`'s "0", measured on a canvas. */
export function measureAdvance(stack: string): number {
	const ctx = document.createElement("canvas").getContext("2d");
	if (!ctx) return 0;
	ctx.font = `100px ${stack}`;
	return ctx.measureText("0").width / 100;
}

/** Loads the faces with text that pulls in the subsets terminals use. */
export const loadFaces = (faces: string[]) => Promise.all(faces.map((f) => document.fonts.load(f, SAMPLE)));

let here: TypeControl | undefined;

/** This browser's terminal typography, kept in step across its tabs. */
export function terminalTypes(): TypeControl {
	if (here) return here;
	const c = typeControl({ getItem: (k) => localStorage.getItem(k), setItem: (k, v) => localStorage.setItem(k, v), removeItem: (k) => localStorage.removeItem(k) });
	window.addEventListener("storage", (e: StorageEvent) => (e.key === null || e.key === ACCOUNT || e.key === DEVICE) && c.reload());
	return (here = c);
}

interface KeyLike {
	type: string;
	key: string;
	ctrlKey: boolean;
	metaKey: boolean;
	altKey: boolean;
}

/** The text size shortcut a key press is, as the browser's own zoom keys:
 * 1 larger, -1 smaller, 0 back to the account's size; null for any other key. */
export function sizeKey(e: KeyLike): 1 | -1 | 0 | null {
	if (e.type !== "keydown" || e.altKey || !(e.metaKey || e.ctrlKey)) return null;
	if (e.key === "=" || e.key === "+") return 1;
	if (e.key === "-" || e.key === "_") return -1;
	return e.key === "0" ? 0 : null;
}
