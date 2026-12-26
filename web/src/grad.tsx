// The noisy gradient demo: a placement system (grad-place.ts) decides where grain goes, the chosen texture
// (grad-specs.ts) how it prints. Every placed field is painted for its element and laid into that element's own
// background, under its content, capped near the text over it. A small bar shows both: the digit keys pick the
// placement, the left and right keys (or its arrows) step through the shortlisted textures, or on empty moments
// through its treatments (grad-empty.ts). ?place=N&grad=N&empty=N in the address open one; the choice is kept in
// this browser.

import { useEffect, useState } from "preact/hooks";
import { blob, contrast, edge, horizon, hex, luminance, max, paint, scaleBy, smooth, type Busy, type Layer, type RGB, type Shape } from "./grad-paint";
import { TREATMENTS } from "./grad-specs";
import { gradFrom } from "./grad-pick";
import { PLACES, SECTION_INKS, SHORTLIST, STATUS_PRINT, capTarget, dress, placeFrom, sectionOf, shift, statusOf, stepIn } from "./grad-place";
import { EMPTIES, emptyFrom } from "./grad-empty";
import "./grad.css";

const GKEY = "dine.grad", PKEY = "dine.place", EKEY = "dine.empty";
const COUNT = TREATMENTS.length;

const stored = (k: string) => {
	try {
		return localStorage.getItem(k);
	} catch {
		return null;
	}
};
const keep = (k: string, v: number) => {
	try {
		localStorage.setItem(k, String(v));
	} catch {
		// Private windows: the choice lasts this page only.
	}
};

let grad = gradFrom(location.search, stored(GKEY), COUNT);
let place = placeFrom(location.search, stored(PKEY), PLACES.length - 1);
let empty = emptyFrom(location.search, stored(EKEY), EMPTIES.length);
const listeners = new Set<() => void>();

export const gradName = (n: number) => (n === 0 ? "First pass" : TREATMENTS[n - 1].name);
export const gradFamily = (n: number) => (n === 0 ? "First pass" : TREATMENTS[n - 1].family);

/** Keeps a choice, and the address too where it names one, so a reload shows what is on screen. */
function choose(g: number, p: number, e = empty) {
	grad = g;
	place = p;
	empty = e;
	keep(GKEY, g);
	keep(PKEY, p);
	keep(EKEY, e);
	const u = new URL(location.href);
	if (u.searchParams.has("grad")) u.searchParams.set("grad", String(g));
	if (u.searchParams.has("place")) u.searchParams.set("place", String(p));
	if (u.searchParams.has("empty")) u.searchParams.set("empty", String(e));
	if (u.href !== location.href) history.replaceState(history.state, "", u);
	for (const l of listeners) l();
	schedule(true);
}

// ---------- Reading the page ----------

type Rect = { x: number; y: number; w: number; h: number };
type Text = Busy & { label: string };

/** A field to paint: on `el`, in `box` (its padding box's coordinates, or the window's when `fixed`). */
type Target = {
	key: string;
	el: HTMLElement;
	box: Rect;
	fixed?: boolean;
	layers: Layer[];
	/** The first pass's own options (placement 0): paper and text from tokens, the cap off in its free gutters. */
	legacy?: { paper: string; text: string; target: number; free: Rect[] };
	/** Targets in one group print at one strength (held to the strictest text on any of them), so a field split
	 * across elements shows no seam. */
	group?: string;
	/** Only text the ink lands on holds the field's strength, not text beside it. */
	onInk?: boolean;
};

const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const colour = (v: string, fallback: string): RGB => (/^#[0-9a-f]{6}$/i.test(v) ? hex(v) : hex(fallback));

/** A computed CSS colour as RGB and alpha: rgb(), rgba() or color(srgb ...). */
function parse(c: string): [RGB, number] | null {
	const m = /rgba?\(([\d.]+),\s*([\d.]+),\s*([\d.]+)(?:,\s*([\d.]+))?\)/.exec(c);
	if (m) return [[Number(m[1]) / 255, Number(m[2]) / 255, Number(m[3]) / 255], m[4] === undefined ? 1 : Number(m[4])];
	const s = /color\(srgb\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+))?\)/.exec(c);
	if (s) return [[Number(s[1]), Number(s[2]), Number(s[3])], s[4] === undefined ? 1 : Number(s[4])];
	return null;
}
const over = (c: RGB, a: number, under: RGB): RGB => [0, 1, 2].map((i) => c[i] * a + under[i] * (1 - a)) as unknown as RGB;

/** The flat colour an element's field lies on: its own background and its ancestors', laid over each other. */
function paperOf(el: HTMLElement): RGB {
	if (el.id === "side-nav") return colour(token("--sb-bg"), "#efe7d8");
	const stack: [RGB, number][] = [];
	for (let a: HTMLElement | null = el; a; a = a.parentElement) {
		const c = parse(getComputedStyle(a).backgroundColor);
		if (c && c[1] > 0) stack.push(c);
		if (c && c[1] >= 0.99) break;
	}
	let out = colour(token("--surface"), "#f8f3e9");
	for (let i = stack.length - 1; i >= 0; i--) out = over(stack[i][0], stack[i][1], out);
	return out;
}

/** Where an element's padding box starts, in the window. */
function origin(el: HTMLElement) {
	const r = el.getBoundingClientRect();
	return { x: r.left + el.clientLeft, y: r.top + el.clientTop };
}

/** An element's box in another's padding box. */
function rectIn(el: Element, ref: HTMLElement): Rect {
	const r = el.getBoundingClientRect(), o = origin(ref);
	return { x: r.left - o.x, y: r.top - o.y, w: r.width, h: r.height };
}

const FEATHER = 70;

/** The text (and icons) whose ground is `t`'s field, near its box: in the box's coordinates, each with its colour
 * over the paper and the contrast it keeps. Text on a card, a field or a button of its own is not on the field. */
function textOn(t: Target, paper: RGB): Text[] {
	const o = t.fixed ? { x: 0, y: 0 } : origin(t.el);
	const bx = o.x + t.box.x, by = o.y + t.box.y;
	const near = (r: DOMRect) => r.width > 0 && r.height > 0 && r.right > bx - FEATHER && r.left < bx + t.box.w + FEATHER && r.bottom > by - FEATHER && r.top < by + t.box.h + FEATHER;
	const open = new Map<Element, boolean>();
	const onField = (e: Element): boolean => {
		if (e === t.el) return true;
		const k = open.get(e);
		if (k !== undefined) return k;
		const cs = getComputedStyle(e);
		const bg = parse(cs.backgroundColor);
		const shut = cs.visibility === "hidden" || cs.display === "none" || cs.opacity === "0" || (bg !== null && bg[1] >= 0.5) || (cs.backgroundImage !== "none" && !(e as HTMLElement).dataset?.gp);
		const v = !shut && (e.parentElement ? onField(e.parentElement) : false);
		open.set(e, v);
		return v;
	};
	const out: Text[] = [];
	const add = (r: DOMRect, e: Element, label: string) => {
		const c = parse(getComputedStyle(e).color);
		if (!c) return;
		const ink = over(c[0], c[1], paper);
		out.push({ x: r.left - bx - 2, y: r.top - by - 2, w: r.width + 4, h: r.height + 4, text: ink, target: capTarget(contrast(ink, paper)), label });
	};
	const walker = document.createTreeWalker(t.el, NodeFilter.SHOW_TEXT);
	const range = document.createRange();
	for (let n = walker.nextNode(); n; n = walker.nextNode()) {
		const e = n.parentElement;
		// Decorative text (a breadcrumb's slash, hidden from screen readers too) is not read, so it holds no field.
		if (!e || !n.textContent?.trim() || e.closest(".grad-bar, [aria-hidden=true]")) continue;
		range.selectNodeContents(n);
		const rs = [...range.getClientRects()].filter(near);
		if (!rs.length || !onField(e)) continue;
		for (const r of rs) add(r, e, n.textContent.trim().slice(0, 40));
	}
	for (const s of t.el.querySelectorAll("svg")) {
		const r = s.getBoundingClientRect();
		if (near(r) && s.parentElement && onField(s.parentElement)) add(r, s, "(icon)");
	}
	return out;
}

/** The page's grounds under a set of window points: big, square-cornered elements with a ground of their own (a
 * panel, a bar, the sidebar), not the cards and fields that sit on them. */
function grounds(points: [number, number][]): HTMLElement[] {
	const out = new Set<HTMLElement>();
	for (const [x, y] of points)
		for (const e of document.elementsFromPoint(x, y) as HTMLElement[]) {
			if (e === document.body || e === document.documentElement || e.closest(`.grad-bar, ${CARDS}`)) continue;
			const cs = getComputedStyle(e);
			const bg = parse(cs.backgroundColor);
			const solid = (bg !== null && bg[1] >= 0.5) || cs.backgroundImage !== "none";
			const r = e.getBoundingClientRect();
			if (solid && parseFloat(cs.borderTopLeftRadius) === 0 && r.width >= 200 && r.height >= 30) out.add(e);
		}
	return [...out];
}

/** Fields laid on the grounds under a band of the window, in the window's coordinates: each ground carries its
 * part of one picture, so the picture runs on across them. */
function onGrounds(key: string, area: Rect, points: [number, number][], shape: Shape, layersFor: (s: Shape) => Layer[]): Target[] {
	const W = innerWidth, H = innerHeight;
	return grounds(points).flatMap((g, i) => {
		const r = g.getBoundingClientRect();
		const x0 = Math.max(r.left, area.x, 0), y0 = Math.max(r.top, area.y, 0);
		const x1 = Math.min(r.right, area.x + area.w, W), y1 = Math.min(r.bottom, area.y + area.h, H);
		if (x1 - x0 < 1 || y1 - y0 < 1) return [];
		const box = { x: Math.round(x0), y: Math.round(y0), w: Math.round(x1 - x0), h: Math.round(y1 - y0) };
		return [{ key: `${key}-${i}`, el: g, box, fixed: true, layers: layersFor(shift(shape, box.x, box.y, W, H)) }];
	});
}

const all = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)].filter((e) => e.getClientRects().length && !e.closest(".grad-bar"));
const panel = () => document.querySelector<HTMLElement>(".shell-body");
const sizeOf = (el: HTMLElement): Rect => ({ x: 0, y: 0, w: el.clientWidth, h: el.clientHeight });

/** The texture's own layers, the same on every page. */
function texture(n: number): Layer[] {
	const t = TREATMENTS[(n || 1) - 1];
	return typeof t.main === "function" ? t.main("chat") : t.main;
}

/** A field over a whole element: its padding box. */
const whole = (key: string, el: HTMLElement, layers: (w: number, h: number) => Layer[]): Target => {
	const b = sizeOf(el);
	return { key, el, box: b, layers: layers(b.w, b.h) };
};

// ---------- The placements ----------

function scattered(n: number): Target[] {
	const t = TREATMENTS[n - 1];
	const out: Target[] = [];
	const dark = luminance(colour(token("--surface"), "#f8f3e9")) < 0.2;
	const side = document.getElementById("side-nav");
	if (side) out.push({ key: "side", el: side, box: sizeOf(side), layers: t.side, legacy: { paper: "--sb-bg", text: "--sb-label", target: 4.6, free: sideFree(side) } });
	const main = panel();
	if (!main) return out;
	const view = main.dataset.view ?? "";
	const layers = typeof t.main === "function" ? t.main(view) : t.main;
	out.push({ key: `main:${view}`, el: main, box: sizeOf(main), layers, legacy: { paper: "--surface", text: "--ink", target: dark ? 6.2 : 6.5, free: mainFree(main) } });
	const card = document.querySelector<HTMLElement>(".fleet-card");
	if (card) {
		const own = t.card ?? layers.slice(0, 1).map((l) => ({ ...l, shape: blob(1.04, -0.12, 120, 80), dx: 0, dy: 0, fibres: 0 }));
		out.push({ key: "card", el: card, box: sizeOf(card), layers: own, legacy: { paper: "--card", text: "--ink", target: dark ? 6.2 : 6.5, free: [] } });
	}
	return out;
}

/** The masthead's depth: the header bar and the title under it, the same on every page. */
const MAST = 196;

function masthead(n: number): Target[] {
	const main = panel();
	if (!main) return [];
	const inks = SECTION_INKS[sectionOf(main.dataset.view ?? "")];
	const W = main.clientWidth;
	const band = edge("top", MAST);
	const out: Target[] = [{ key: "mast", el: main, box: { x: 0, y: 0, w: W, h: MAST + 30 }, layers: dress(texture(n), band, inks), group: "mast" }];
	const bar = main.querySelector<HTMLElement>(".page-bar");
	if (bar) {
		const at = rectIn(bar, main);
		out.push({ key: "mast-bar", el: bar, box: sizeOf(bar), layers: dress(texture(n), shift(band, at.x, at.y, W, MAST), inks), group: "mast" });
	}
	return out;
}

const NEEDS = ":is(.ag-state.needs, .ag-state.stalled)";

function attention(n: number): Target[] {
	const items = all(`.chat-card.is-pending, .agent-card:has(${NEEDS}), li.ag-row:has(${NEEDS}), .side-item:has(.side-dot), .bell-btn:has(.bell-count)`);
	const bar = document.querySelector<HTMLElement>(".page-bar");
	if (bar && document.querySelector(".term-screen:is(.tone-needs, .tone-stalled)")) items.push(bar);
	// The same ember wash on each, from its top left corner, sized to it.
	return items.map((el, i) => whole(`att-${i}`, el, (w, h) => dress(texture(n), blob(0, 0, Math.max(w * 0.7, 60), Math.max(h * 1.25, 56)), SECTION_INKS.chat)));
}

function statuses(): Target[] {
	const out: Target[] = [];
	const seen = new Set<HTMLElement>();
	// Each status's own print, centred on its mark (or where the mark would be).
	const mark = (key: string, el: HTMLElement, at: { x: number; y: number }, classes: string) => {
		const p = STATUS_PRINT[statusOf(classes)];
		if (!p || seen.has(el)) return;
		seen.add(el);
		const shape = shift(blob(0, 0, 230, Math.max(el.clientHeight * 1.1, 40), {}), -at.x, -at.y, 1, 1);
		out.push(whole(key, el, () => [{ ink: p.ink, screen: p.screen, shape, k: 0.55 }]));
	};
	all(".ag-state").forEach((s, i) => {
		const item = s.closest<HTMLElement>(".agent-card, li.ag-row") ?? s;
		const r = rectIn(s, item);
		mark(`st-${i}`, item, { x: r.x + r.w / 2, y: r.y + r.h / 2 }, s.className);
	});
	all(".host-card.off").forEach((c, i) => mark(`st-host-${i}`, c, { x: c.clientWidth - 60, y: 40 }, "failed"));
	const term = document.querySelector<HTMLElement>(".term-screen");
	const bar = document.querySelector<HTMLElement>(".page-bar");
	if (term && bar) mark("st-bar", bar, { x: 60, y: bar.clientHeight / 2 }, term.className);
	return out;
}

/** The horizon's height: where its light starts above the foot of the window, the same on every page. */
const HZ = 250;

function horizonOf(n: number): Target[] {
	const main = panel();
	if (!main) return [];
	const p = main.getBoundingClientRect();
	const W = innerWidth, H = innerHeight;
	const pts: [number, number][] = [];
	for (let x = p.left + 8; x < Math.min(p.right, W) - 4; x += 48) for (const y of [H - 2, H - HZ / 2, H - HZ + 6]) pts.push([x, y]);
	const shape: Shape = (x, y, w, h) => horizon((h - HZ) / h, 1)(x, y, w, h);
	return onGrounds("hz", { x: p.left, y: H - HZ - 10, w: p.width, h: HZ + 10 }, pts, shape, (s) => dress(texture(n), s));
}

function spine(n: number): Target[] {
	const side = document.getElementById("side-nav");
	if (!side) return [];
	const inks = SECTION_INKS[sectionOf(panel()?.dataset.view ?? "")];
	// A strip down the sidebar's inner edge, and a pool at its foot.
	return [whole("spine", side, () => dress(texture(n), max(edge("right", 78), scaleBy(horizon(0.58, 1.02), 0.9)), inks))];
}

const CARDS = ".chat-card, .agent-card, .ag-table, .host-card, .id-card, .fleet-card, .panel, .dock, .card, .chat-compose";

function cards(n: number): Target[] {
	const list = all(CARDS).filter((c) => c.offsetWidth >= 120 && c.offsetHeight >= 44);
	const top = list.filter((c) => !list.some((d) => d !== c && d.contains(c)));
	// The same corner, size and angle on every card, however big.
	return top.map((c, i) => {
		const w = c.clientWidth, h = c.clientHeight;
		const bw = Math.min(w, 380), bh = Math.min(h, 240);
		const shape = shift(blob(1, 0, 300, 170, { rot: -20 }), w - bw, 0, w, h);
		return { key: `card-${i}`, el: c, box: { x: w - bw, y: 0, w: bw, h: bh }, layers: dress(texture(n), shape) };
	});
}

/** Every empty page's message carries this class: a section with nothing yet, a search or filter that finds
 * nothing, the first chat, the orchestrator's setup and sign in. */
const NOTHING = ".nothing-yet";

/** Grounds a print lies on: the page and the cards on it. Controls sit on top of the print, unprinted. */
const CONTROLS = "button, a, input, textarea, select, label, summary, code, pre, kbd, [role=button], [role=tab], .btn, .skeleton, .grad-bar";

/** An empty page's message: its headline, else its one line of text, as the box its words fill in the window. */
function messageOf(e: HTMLElement): Rect | null {
	const m = e.matches("p") ? e : (e.querySelector<HTMLElement>("h1, h2") ?? e.querySelector<HTMLElement>("p") ?? e);
	const range = document.createRange();
	range.selectNodeContents(m);
	const r = range.getBoundingClientRect();
	return r.width > 0 && r.height > 0 ? { x: r.left, y: r.top, w: r.width, h: r.height } : null;
}

/** The grounds seen under a window area, page and cards alike: at each point the topmost element with a ground of
 * its own, unless that is a control. */
function underArea(area: Rect): HTMLElement[] {
	const out = new Set<HTMLElement>(), solid = new Map<Element, boolean>();
	const ground = (e: Element) => {
		let v = solid.get(e);
		if (v === undefined) {
			const cs = getComputedStyle(e);
			const bg = parse(cs.backgroundColor);
			v = (bg !== null && bg[1] >= 0.5) || cs.backgroundImage !== "none";
			solid.set(e, v);
		}
		return v;
	};
	for (let y = area.y + 2; y < area.y + area.h; y += 16)
		for (let x = area.x + 2; x < area.x + area.w; x += 16) {
			const top = (document.elementsFromPoint(x, y) as HTMLElement[]).find((e) => e !== document.documentElement && ground(e));
			if (top && !top.closest(CONTROLS)) out.add(top);
		}
	return [...out];
}

function emptyMoments(): Target[] {
	const t = EMPTIES[empty - 1];
	const main = panel();
	const clip = main?.getBoundingClientRect() ?? new DOMRect(0, 0, innerWidth, innerHeight);
	// Sign in sits in no section: its print is the chat's ember, the app's own colour.
	const section = main ? sectionOf(main.dataset.view ?? "") : "chat";
	return all(NOTHING)
		.filter((e) => !e.parentElement?.closest(NOTHING))
		.flatMap((e, i) => {
			const head = messageOf(e);
			if (!head) return [];
			const { frame, layers } = t.print({ head, section });
			const x0 = Math.max(frame.x, clip.left, 0), y0 = Math.max(frame.y, clip.top, 0);
			const x1 = Math.min(frame.x + frame.w, clip.right, innerWidth), y1 = Math.min(frame.y + frame.h, clip.bottom, innerHeight);
			if (x1 - x0 < 1 || y1 - y0 < 1) return [];
			const area = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
			return underArea(area).flatMap((g, j): Target[] => {
				const r = g.getBoundingClientRect();
				const bx = Math.max(r.left, area.x), by = Math.max(r.top, area.y);
				const bw = Math.min(r.right, area.x + area.w) - bx, bh = Math.min(r.bottom, area.y + area.h) - by;
				if (bw < 1 || bh < 1) return [];
				const box = { x: Math.round(bx), y: Math.round(by), w: Math.round(bw), h: Math.round(bh) };
				const placed = layers.map((l) => ({ ...l, shape: shift(l.shape, box.x, box.y, 1, 1) }));
				return [{ key: `empty-${i}-${j}`, el: g, box, fixed: true, layers: placed, group: `empty-${i}`, onInk: true }];
			});
		});
}

/** Whether any ink of a field lands on a text's box (in the field's coordinates). */
function inkOn(layers: readonly Layer[], r: Rect, w: number, h: number): boolean {
	for (let j = 0; j <= 4; j++)
		for (let i = 0; i <= 8; i++) {
			const x = r.x - 4 + ((r.w + 8) * i) / 8, y = r.y - 4 + ((r.h + 8) * j) / 4;
			if (layers.some((l) => l.shape(x - (l.dx ?? 0), y - (l.dy ?? 0), w, h) > 0.01)) return true;
		}
	return false;
}

/** The frame's depth from the window's edge. */
const EDGE = 30;

function frame(n: number): Target[] {
	const W = innerWidth, H = innerHeight;
	const shape: Shape = (x, y, w, h) => {
		const d = Math.min(x, y, w - x, h - y);
		return 1 - smooth(2, EDGE, d);
	};
	// Only the strips along the edges are painted, each on the grounds under it.
	const strips: Rect[] = [
		{ x: 0, y: 0, w: W, h: EDGE + 12 },
		{ x: 0, y: H - EDGE - 12, w: W, h: EDGE + 12 },
		{ x: 0, y: 0, w: EDGE + 12, h: H },
		{ x: W - EDGE - 12, y: 0, w: EDGE + 12, h: H },
	];
	return strips.flatMap((s, i) => {
		const pts: [number, number][] = [];
		for (let x = s.x + 3; x < s.x + s.w; x += 40) for (let y = s.y + 3; y < s.y + s.h; y += 40) pts.push([x, y], [Math.min(x + 20, s.x + s.w - 2), Math.min(y + EDGE - 8, s.y + s.h - 2)]);
		return onGrounds(`frame-${i}`, s, pts, shape, (sh) => dress(texture(n), sh));
	});
}

function targets(p: number, n: number): Target[] {
	if (p === 0) return n ? scattered(n) : [];
	return [masthead, attention, () => statuses(), horizonOf, spine, cards, () => emptyMoments(), frame, () => []][p - 1](n || 1);
}

// The first pass's free paper, kept for placement 0.

/** Where the sidebar has no words: between the nav and the fleet card, and under the card (it has its own ground). */
function sideFree(el: HTMLElement) {
	const box = el.getBoundingClientRect();
	const navs = [...el.querySelectorAll<HTMLElement>(".side-main, .side-head, .side-brand, h2, .side-label")];
	const top = Math.max(0, ...navs.map((n) => n.getBoundingClientRect().bottom - box.top)) + 10;
	const foot = el.querySelector<HTMLElement>(".side-foot");
	const card = el.querySelector<HTMLElement>(".fleet-card");
	const bottom = (foot ?? card)?.getBoundingClientRect().top ?? box.bottom;
	const out = [{ x: 0, y: top, w: box.width, h: bottom - box.top - 10 - top }];
	if (card) {
		const r = card.getBoundingClientRect();
		out.push({ x: r.left - box.left, y: r.top - box.top, w: r.width, h: r.height });
	}
	return out.filter((r) => r.h > 0);
}

/** The page panel's free paper: the gutters either side of the content's column, below the header bar. */
function mainFree(el: HTMLElement) {
	const box = el.getBoundingClientRect();
	const bar = el.querySelector<HTMLElement>(".page-bar");
	const top = bar ? bar.getBoundingClientRect().bottom - box.top : 0;
	const out: Rect[] = [];
	const main = el.querySelector<HTMLElement>("main");
	if (!main) return out;
	let left = Infinity, right = -Infinity;
	const walk = (p: HTMLElement, depth: number) => {
		for (const c of p.children) {
			const r = c.getBoundingClientRect();
			if (!r.width || !r.height) continue;
			if (r.width >= box.width * 0.95 && depth < 4) walk(c as HTMLElement, depth + 1);
			else {
				left = Math.min(left, r.left - box.left);
				right = Math.max(right, r.right - box.left);
			}
		}
	};
	walk(main, 0);
	if (left === Infinity) return out;
	const pad = 20;
	out.push({ x: 0, y: top, w: left - pad, h: box.height - top }, { x: right + pad, y: top, w: box.width - right - pad, h: box.height - top });
	return out.filter((r) => r.w > 0 && r.h > 0);
}

// ---------- Painting ----------

type Painted = { url: string; pw: number; ph: number; scale: number; data: Uint8ClampedArray; paper: RGB; text: Text[] };
const cache = new Map<string, Painted>();
const shown = new Map<Target, Painted>();

const seedOf = (s: string) => [...s].reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) | 0, 7) & 0xffff;
const q8 = (r: Rect) => ({ x: Math.round(r.x / 8) * 8, y: Math.round(r.y / 8) * 8, w: Math.round(r.w / 8) * 8, h: Math.round(r.h / 8) * 8 });

/** Paints a field held to `text` (its group's); `own` is the text on this piece, kept for the audit. */
async function draw(t: Target, scale: number, paper: RGB, text: Text[], own: Text[]): Promise<Painted> {
	const dark = luminance(paper) < 0.2;
	const pw = Math.max(1, Math.round(t.box.w * scale)), ph = Math.max(1, Math.round(t.box.h * scale));
	const c = document.createElement("canvas");
	c.width = pw;
	c.height = ph;
	const ctx = c.getContext("2d")!;
	const img = ctx.createImageData(pw, ph);
	const L = t.legacy;
	const strict = text.reduce<Text | null>((a, b) => (!a || contrast(b.text, paper) < contrast(a.text, paper) ? b : a), null);
	paint(img.data, pw, ph, t.layers, {
		seed: 1000 + grad + seedOf(t.group ?? t.key),
		scale,
		dark,
		paper,
		text: L ? colour(token(L.text), "#2a241b") : (strict?.text ?? colour(token("--ink"), "#2a241b")),
		target: L ? L.target : 4.5,
		free: L?.free.map(q8),
		// A field on the window's picture keys its screens to the window, so its pieces on the page and its cards meet.
		...(t.fixed ? { ox: t.box.x, oy: t.box.y } : {}),
		// One strength over the whole field (held to the strictest text on it), so its tone never dips into holes round text.
		flat: true,
	});
	// On light paper the painter gives ink multiplied onto white; as colour and alpha it lies over any ground.
	if (!dark) {
		const d = img.data;
		for (let i = 0; i < d.length; i += 4) {
			const m = Math.min(d[i], d[i + 1], d[i + 2]);
			if (m >= 255) {
				d[i + 3] = 0;
				continue;
			}
			const a = 255 - m;
			for (let j = 0; j < 3; j++) d[i + j] = ((d[i + j] - m) * 255) / a;
			d[i + 3] = a;
		}
	}
	ctx.putImageData(img, 0, 0);
	// A data URL: the app's content security policy allows data: images, not blob: ones.
	await new Promise((r) => setTimeout(r));
	return { url: c.toDataURL("image/png"), pw, ph, scale, data: img.data, paper, text: own };
}

let style: HTMLStyleElement | null = null;
let busy = false, again = false, lastSig = "";
const orig = new WeakMap<HTMLElement, Record<string, string>>();
const tagged = new Set<HTMLElement>();
const PROPS = ["background-image", "background-position", "background-size", "background-repeat", "background-attachment"] as const;

/** An element's own background, read before a field is first laid on it. */
function original(el: HTMLElement) {
	let o = orig.get(el);
	if (!o) {
		const cs = getComputedStyle(el);
		o = Object.fromEntries(PROPS.map((p) => [p, cs.getPropertyValue(p)]));
		orig.set(el, o);
	}
	return o;
}

async function repaint(force: boolean) {
	if (busy) {
		again = true;
		return;
	}
	const p = place, n = grad, e = empty;
	const root = document.documentElement;
	root.classList.toggle("grad", p > 0 || n > 0);
	root.dataset.place = String(p);
	root.dataset.grad = String(n || 1);
	const scale = Math.min(2, window.devicePixelRatio || 1);
	const list = targets(p, n).filter((t) => t.box.w >= 1 && t.box.h >= 1);
	for (const t of list) if (!t.el.dataset.gp) original(t.el);
	const read = list.map((t) => {
		const paper = t.legacy ? colour(token(t.legacy.paper), "#f8f3e9") : paperOf(t.el);
		const near = t.legacy ? [] : textOn(t, paper);
		const text = t.onInk ? near.filter((r) => inkOn(t.layers, r, t.box.w, t.box.h)) : near;
		const box = { x: Math.round(t.box.x), y: Math.round(t.box.y), w: Math.round(t.box.w), h: Math.round(t.box.h) };
		const words = text.map((r) => `${Math.round(r.x)},${Math.round(r.y)},${Math.round(r.w)}`).join(";");
		const key = `${p}|${n}|${p === 7 ? e : ""}|${t.key}|${JSON.stringify(box)}|${paper.map((v) => v.toFixed(3))}|${scale}|${words}|${t.legacy ? JSON.stringify(t.legacy.free.map(q8)) : ""}`;
		return { t: { ...t, box }, paper, text, own: text, key };
	});
	for (const r of read) if (r.t.group) r.text = read.filter((o) => o.t.group === r.t.group).flatMap((o) => o.text);
	const sig = `${p}|${n}|${e}\n` + read.map((r) => r.key).join("\n");
	if (!force && sig === lastSig) return;
	lastSig = sig;
	busy = true;
	root.dataset.gradBusy = "1";
	try {
		const now = new Map<Target, Painted>();
		const per = new Map<HTMLElement, { t: Target; p: Painted }[]>();
		for (const r of read) {
			let painted = cache.get(r.key);
			if (!painted) {
				painted = await draw(r.t, scale, r.paper, r.text, r.own);
				cache.set(r.key, painted);
				if (cache.size > 80) cache.delete(cache.keys().next().value!);
			}
			if (p !== place || n !== grad || e !== empty) return;
			now.set(r.t, painted);
			per.set(r.t.el, [...(per.get(r.t.el) ?? []), { t: r.t, p: painted }]);
		}
		const rules: string[] = [];
		let id = 0;
		for (const [el, fields] of per) {
			const o = original(el);
			el.dataset.gp = String(++id);
			tagged.add(el);
			// The element's own background stays under the fields.
			const mine = o["background-image"] !== "none";
			const val = (list: string[], prop: (typeof PROPS)[number]) => [...list, ...(mine ? [o[prop]] : [])].join(", ");
			rules.push(
				`html.grad [data-gp="${id}"]{` +
					`background-image:${val(fields.map((f) => `url(${f.p.url})`), "background-image")}!important;` +
					`background-position:${val(fields.map((f) => `${f.t.box.x}px ${f.t.box.y}px`), "background-position")}!important;` +
					`background-size:${val(fields.map((f) => `${f.t.box.w}px ${f.t.box.h}px`), "background-size")}!important;` +
					`background-repeat:${val(fields.map(() => "no-repeat"), "background-repeat")}!important;` +
					`background-attachment:${val(fields.map((f) => (f.t.fixed ? "fixed" : "scroll")), "background-attachment")}!important}`,
			);
		}
		for (const el of tagged)
			if (!per.has(el)) {
				delete el.dataset.gp;
				tagged.delete(el);
			}
		style ??= document.head.appendChild(document.createElement("style"));
		style.textContent = rules.join("\n");
		shown.clear();
		for (const [t, pp] of now) shown.set(t, pp);
		root.dataset.gradDone = `${p}:${n}:${e}`;
	} finally {
		busy = false;
		delete root.dataset.gradBusy;
		if (again) {
			again = false;
			queueMicrotask(() => repaint(true));
		}
	}
}

let timer = 0;
function schedule(force = false) {
	clearTimeout(timer);
	timer = window.setTimeout(() => repaint(force), force ? 0 : 120);
}

/** The text over the fields and its contrast with the field's mean colour under it, on its paper: lowest first. */
function audit() {
	const out: { text: string; ratio: number; where: string }[] = [];
	for (const [t, p] of shown)
		for (const r of p.text) {
			if (r.label === "(icon)") continue;
			const x0 = Math.max(0, Math.floor((r.x + 2) * p.scale)), x1 = Math.min(p.pw, Math.ceil((r.x + r.w - 2) * p.scale));
			const y0 = Math.max(0, Math.floor((r.y + 2) * p.scale)), y1 = Math.min(p.ph, Math.ceil((r.y + r.h - 2) * p.scale));
			const s = [0, 0, 0];
			let cnt = 0;
			for (let y = y0; y < y1; y++)
				for (let x = x0; x < x1; x++) {
					const q = (y * p.pw + x) * 4, a = p.data[q + 3] / 255;
					for (let i = 0; i < 3; i++) s[i] += (p.data[q + i] / 255) * a + p.paper[i] * (1 - a);
					cnt++;
				}
			if (!cnt) continue;
			out.push({ text: r.label, ratio: Math.round(contrast(r.text, s.map((v) => v / cnt) as unknown as RGB) * 100) / 100, where: t.key });
		}
	return out.sort((a, b) => a.ratio - b.ratio);
}

let started = false;
function start() {
	if (started) return;
	started = true;
	window.addEventListener("resize", () => schedule());
	window.addEventListener("scroll", () => schedule(), { passive: true, capture: true });
	window.setInterval(() => schedule(), 400);
	(window as unknown as { __grad: object }).__grad = {
		audit,
		go: (g: number) => choose(g, place),
		empty: (e: number) => choose(grad, place, e),
		place: (p: number) => choose(grad, p),
		count: COUNT,
		name: gradName,
		family: gradFamily,
		fields: () => [...shown.keys()].map((t) => ({ key: t.key, el: `${t.el.tagName.toLowerCase()}.${[...t.el.classList].join(".")}`, box: t.box })),
	};
	schedule(true);
}

/** The approved wash (placement 9, texture 101) and its grain, painted without the demo's bar. */
export function pinWash() {
	choose(101, 9);
	start();
}

// ---------- The bar ----------

const typing = (e: KeyboardEvent) => {
	const t = e.target as HTMLElement | null;
	if (!t) return false;
	return t.isContentEditable || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || (t instanceof HTMLInputElement && !["checkbox", "radio", "button"].includes(t.type));
};

/** The arrows step through the textures, or on empty moments through its treatments, round the ends. */
const step = (d: number) => (place === 7 ? choose(grad, place, ((empty - 1 + d + EMPTIES.length) % EMPTIES.length) + 1) : choose(stepIn(SHORTLIST, grad, d), place));

export function GradBar() {
	const [, render] = useState(0);
	useEffect(() => {
		start();
		const l = () => render((v) => v + 1);
		listeners.add(l);
		const onKey = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented) return;
			const t = e.target as HTMLInputElement;
			const inField = typing(e);
			if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
				// In a field only while it is empty: its caret has nowhere to go.
				if (inField && (t.value ?? t.textContent ?? "") !== "") return;
				e.preventDefault();
				step(e.key === "ArrowLeft" ? -1 : 1);
			} else if (!inField && /^\d$/.test(e.key) && Number(e.key) < PLACES.length) choose(grad, Number(e.key));
		};
		window.addEventListener("keydown", onKey);
		return () => {
			listeners.delete(l);
			window.removeEventListener("keydown", onKey);
		};
	}, []);
	const pl = PLACES[place];
	const em = place === 7 ? EMPTIES[empty - 1] : null;
	return (
		<div class="grad-bar" role="group" aria-label="Noisy gradient">
			<span class="grad-place" aria-live="polite">
				<b>
					{place} {pl.name}
				</b>
				: {em ? em.rule : pl.rule}
			</span>
			<span class="grad-tex">
				<button type="button" class="grad-step" aria-label={em ? "Previous treatment" : "Previous texture"} onClick={() => step(-1)}>
					‹
				</button>
				<span class="grad-name">
					{em ? `${empty}/${EMPTIES.length} ${em.name}` : `#${grad} ${gradName(grad)}`}
					{place === 3 && <span class="grad-off"> (not used here)</span>}
				</span>
				<button type="button" class="grad-step" aria-label={em ? "Next treatment" : "Next texture"} onClick={() => step(1)}>
					›
				</button>
			</span>
		</div>
	);
}
