// The noisy gradient demo: paints the chosen treatment (grad-specs.ts) onto every field of the app (the sidebar,
// the page panel, the fleet card) and a small bar to step through them: the arrows, the left and right keys, or a
// number then Enter. ?grad=N in the address opens one; the choice is kept in this browser.

import { useEffect, useRef, useState } from "preact/hooks";
import { blob, contrast, hex, luminance, paint, type Layer, type RGB } from "./grad-paint";
import { TREATMENTS, type Treatment } from "./grad-specs";
import { gradFrom, stepGrad } from "./grad-pick";
import "./grad.css";

const KEY = "dine.grad";
const COUNT = TREATMENTS.length;

const stored = () => {
	try {
		return localStorage.getItem(KEY);
	} catch {
		return null;
	}
};

let current = gradFrom(location.search, stored(), COUNT);
const listeners = new Set<(n: number) => void>();

export const gradName = (n: number) => (n === 0 ? "First pass" : TREATMENTS[n - 1].name);
export const gradFamily = (n: number) => (n === 0 ? "First pass" : TREATMENTS[n - 1].family);

function go(n: number) {
	current = n;
	try {
		localStorage.setItem(KEY, String(n));
	} catch {
		// Private windows: the choice lasts this page only.
	}
	for (const l of listeners) l(n);
	schedule(true);
}

// ---------- Painting the surfaces ----------

type Surface = { id: "side" | "main" | "card"; el: HTMLElement; sel: string; view: string };

function surfaces(): Surface[] {
	const out: Surface[] = [];
	const side = document.getElementById("side-nav");
	if (side) out.push({ id: "side", el: side, sel: "#side-nav", view: "" });
	const main = document.querySelector<HTMLElement>(".shell-body");
	if (main) {
		const view = main.dataset.view ?? "";
		out.push({ id: "main", el: main, sel: `.shell-body[data-view="${view}"]`, view });
	}
	const card = document.querySelector<HTMLElement>(".fleet-card");
	if (card) out.push({ id: "card", el: card, sel: ".fleet-card", view: "" });
	return out;
}

function layersFor(t: Treatment, s: Surface): Layer[] {
	const main = typeof t.main === "function" ? t.main(s.view) : t.main;
	if (s.id === "side") return t.side;
	if (s.id === "main") return main;
	return t.card ?? main.slice(0, 1).map((l) => ({ ...l, shape: blob(1.04, -0.12, 120, 80), dx: 0, dy: 0, fibres: 0 }));
}

const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const colour = (v: string, fallback: string): RGB => (/^#[0-9a-f]{6}$/i.test(v) ? hex(v) : hex(fallback));

/** Where the sidebar has no words: between the nav and the fleet card, and under the card (it has its own ground). */
function freeRects(s: Surface) {
	if (s.id === "main") return mainFree(s.el);
	if (s.id !== "side") return [];
	const box = s.el.getBoundingClientRect();
	const navs = [...s.el.querySelectorAll<HTMLElement>(".side-main, .side-head, .side-brand, h2, .side-label")];
	const top = Math.max(0, ...navs.map((n) => n.getBoundingClientRect().bottom - box.top)) + 10;
	const foot = s.el.querySelector<HTMLElement>(".side-foot");
	const card = s.el.querySelector<HTMLElement>(".fleet-card");
	const bottom = (foot ?? card)?.getBoundingClientRect().top ?? box.bottom;
	const out = [{ x: 0, y: top, w: box.width, h: bottom - box.top - 10 - top }];
	if (card) {
		const r = card.getBoundingClientRect();
		out.push({ x: r.left - box.left, y: r.top - box.top, w: r.width, h: r.height });
	}
	return out.filter((r) => r.h > 0);
}

/** The page panel's free paper: the gutters either side of the content's column, below the header bar, which stay
 * clear as the page scrolls. */
function mainFree(el: HTMLElement) {
	const box = el.getBoundingClientRect();
	const bar = el.querySelector<HTMLElement>(".page-bar");
	const top = bar ? bar.getBoundingClientRect().bottom - box.top : 0;
	const out: { x: number; y: number; w: number; h: number }[] = [];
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

type Painted = { url: string; pw: number; ph: number; scale: number; data: Uint8ClampedArray; paper: RGB; dark: boolean };
const cache = new Map<string, Painted>();
const shown = new Map<string, Painted>();

type Rect = { x: number; y: number; w: number; h: number };

async function draw(n: number, s: Surface, w: number, h: number, scale: number, free: Rect[]): Promise<Painted> {
	const paperVar = s.id === "side" ? "--sb-bg" : s.id === "card" ? "--card" : "--surface";
	const paper = colour(token(paperVar), "#f8f3e9");
	// The sidebar's lightest words (its group labels, the profile name) set its cap; the page's body ink sets the
	// page's, held higher so its secondary text stays readable too.
	const text = colour(token(s.id === "side" ? "--sb-label" : "--ink"), "#2a241b");
	const dark = luminance(paper) < 0.2;
	const target = s.id === "side" ? 4.6 : dark ? 6.2 : 6.5;
	const pw = Math.max(1, Math.round(w * scale)), ph = Math.max(1, Math.round(h * scale));
	const c = document.createElement("canvas");
	c.width = pw;
	c.height = ph;
	const ctx = c.getContext("2d")!;
	const img = ctx.createImageData(pw, ph);
	paint(img.data, pw, ph, layersFor(TREATMENTS[n - 1], s), { seed: 1000 + n, scale, dark, paper, text, target, free });
	ctx.putImageData(img, 0, 0);
	// A data URL: the app's content security policy allows data: images, not blob: ones.
	await new Promise((r) => setTimeout(r));
	return { url: c.toDataURL("image/png"), pw, ph, scale, data: img.data, paper, dark };
}

let style: HTMLStyleElement | null = null;
let busy = false, again = false, lastSig = "";

async function repaint(force: boolean) {
	if (busy) {
		again = true;
		return;
	}
	const n = current;
	const root = document.documentElement;
	root.classList.toggle("grad", n > 0);
	const list = surfaces();
	const scale = Math.min(2, window.devicePixelRatio || 1);
	const dark = luminance(colour(token("--surface"), "#f8f3e9")) < 0.2;
	// The free paper is part of what is painted: the page's column can move once its content has loaded.
	const sizes = list.map((s) => {
		const free = freeRects(s).map((r) => ({ x: Math.round(r.x / 8) * 8, y: Math.round(r.y / 8) * 8, w: Math.round(r.w / 8) * 8, h: Math.round(r.h / 8) * 8 }));
		return [s, Math.round(s.el.clientWidth), Math.round(s.el.clientHeight), free, JSON.stringify(free)] as const;
	});
	const sig = `${n}|${dark}|${scale}|${sizes.map(([s, w, h, , f]) => `${s.id}:${s.view}:${w}x${h}:${f}`).join(",")}`;
	if (!force && sig === lastSig) return;
	lastSig = sig;
	if (n === 0 || !list.length) {
		if (style) style.textContent = "";
		root.dataset.gradDone = String(n);
		return;
	}
	busy = true;
	root.dataset.gradBusy = "1";
	try {
		const rules: string[] = [];
		shown.clear();
		for (const [s, w, h, free, f] of sizes) {
			if (!w || !h) continue;
			const key = `${n}|${s.id}|${s.view}|${w}x${h}|${dark}|${scale}|${f}`;
			let p = cache.get(key);
			if (!p) {
				p = await draw(n, s, w, h, scale, free);
				cache.set(key, p);
				if (cache.size > 24) {
					cache.delete(cache.keys().next().value!);
				}
			}
			shown.set(s.id, p);
			rules.push(`html.grad ${s.sel}::before{background:url(${p.url}) 0 0/100% 100% no-repeat;mix-blend-mode:${dark ? "normal" : "multiply"}}`);
		}
		if (n !== current) return;
		style ??= document.head.appendChild(document.createElement("style"));
		style.textContent = rules.join("\n");
		root.dataset.gradDone = String(n);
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

/** The text over the fields and its contrast with the field's mean colour under it: lowest first. */
function audit() {
	const out: { text: string; ratio: number; where: string }[] = [];
	for (const s of surfaces()) {
		const p = shown.get(s.id);
		if (!p) continue;
		const box = s.el.getBoundingClientRect();
		const walker = document.createTreeWalker(s.el, NodeFilter.SHOW_TEXT);
		for (let t = walker.nextNode(); t; t = walker.nextNode()) {
			const el = t.parentElement;
			if (!el || !t.textContent?.trim()) continue;
			const r = el.getBoundingClientRect();
			if (!r.width || r.bottom < box.top || r.top > box.bottom || r.right < box.left || r.left > box.right) continue;
			// Only text whose ground is the field: nothing painted between it and the surface.
			let open = true;
			for (let a: HTMLElement | null = el; a && a !== s.el; a = a.parentElement) {
				const cs = getComputedStyle(a);
				if (cs.visibility === "hidden" || cs.display === "none" || cs.opacity === "0") open = false;
				const bg = cs.backgroundColor;
				if (cs.backgroundImage !== "none" || !(bg === "transparent" || /rgba\(.*,\s*0\)$/.test(bg))) {
					if (!/rgba\(.*,\s*0\.[0-8]\d*\)$/.test(bg)) open = false;
				}
			}
			if (!open) continue;
			const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(getComputedStyle(el).color);
			if (!m) continue;
			const fg: RGB = [Number(m[1]) / 255, Number(m[2]) / 255, Number(m[3]) / 255];
			const x0 = Math.max(0, Math.floor((r.left - box.left) * p.scale)), x1 = Math.min(p.pw, Math.ceil((r.right - box.left) * p.scale));
			const y0 = Math.max(0, Math.floor((r.top - box.top) * p.scale)), y1 = Math.min(p.ph, Math.ceil((r.bottom - box.top) * p.scale));
			let sr = 0, sg = 0, sb = 0, cnt = 0;
			for (let y = y0; y < y1; y++)
				for (let x = x0; x < x1; x++) {
					const q = (y * p.pw + x) * 4, a = p.data[q + 3] / 255;
					const c = [p.data[q] / 255, p.data[q + 1] / 255, p.data[q + 2] / 255];
					const k = p.dark ? [0, 1, 2].map((i) => p.paper[i] * (1 - a) + c[i] * a) : [0, 1, 2].map((i) => p.paper[i] * c[i]);
					sr += k[0];
					sg += k[1];
					sb += k[2];
					cnt++;
				}
			if (!cnt) continue;
			out.push({ text: t.textContent.trim().slice(0, 40), ratio: Math.round(contrast(fg, [sr / cnt, sg / cnt, sb / cnt]) * 100) / 100, where: s.id });
		}
	}
	return out.sort((a, b) => a.ratio - b.ratio);
}

let started = false;
function start() {
	if (started) return;
	started = true;
	window.addEventListener("resize", () => schedule());
	window.setInterval(() => schedule(), 400);
	(window as unknown as { __grad: object }).__grad = { audit, go, count: COUNT, name: gradName, family: gradFamily, free: () => surfaces().map((s) => [s.id, freeRects(s)]) };
	schedule(true);
}

// ---------- The bar ----------

const typing = (e: KeyboardEvent) => {
	const t = e.target as HTMLElement | null;
	if (!t) return false;
	return t.isContentEditable || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement || (t instanceof HTMLInputElement && !["checkbox", "radio", "button"].includes(t.type));
};

export function GradBar() {
	const [n, setN] = useState(current);
	const [typed, setShown] = useState("");
	// The digits so far, for the key handler: a state update only lands a render later, after the next key.
	const buf = useRef("");
	const setTyped = (v: string) => {
		buf.current = v;
		setShown(v);
	};
	useEffect(() => {
		start();
		listeners.add(setN);
		return () => void listeners.delete(setN);
	}, []);
	useEffect(() => {
		const clear = typed ? window.setTimeout(() => setTyped(""), 2500) : 0;
		const onKey = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented) return;
			const t = e.target as HTMLInputElement;
			const inField = typing(e);
			if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
				// In a field only while it is empty: its caret has nowhere to go.
				if (inField && (t.value ?? t.textContent ?? "") !== "") return;
				e.preventDefault();
				setTyped("");
				go(stepGrad(current, e.key === "ArrowLeft" ? -1 : 1, COUNT));
			} else if (!inField && /^\d$/.test(e.key)) {
				setTyped((buf.current + e.key).slice(-3));
			} else if (!inField && e.key === "Enter" && buf.current) {
				e.preventDefault();
				const v = Number(buf.current);
				setTyped("");
				if (v <= COUNT) go(v);
			} else if (e.key === "Escape" && buf.current) setTyped("");
		};
		window.addEventListener("keydown", onKey);
		return () => {
			window.removeEventListener("keydown", onKey);
			clearTimeout(clear);
		};
	}, [typed]);
	return (
		<div class="grad-bar" role="group" aria-label="Noisy gradient">
			<button type="button" class="grad-step" aria-label="Previous gradient" onClick={() => go(stepGrad(n, -1, COUNT))}>
				‹
			</button>
			<span class="grad-name" aria-live="polite">
				{typed ? `Go to #${typed}, Enter` : `#${n} ${gradName(n)}`}
			</span>
			<button type="button" class="grad-step" aria-label="Next gradient" onClick={() => go(stepGrad(n, 1, COUNT))}>
				›
			</button>
		</div>
	);
}
