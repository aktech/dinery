// Empty moments (placement 7): colour only where there is nothing yet. Each treatment is one composition, placed by
// one rule relative to the empty page's message (its headline, or its one line when it has none), at fixed sizes, so
// it sits the same way on every empty page. Pure: the message's box in, the frame and the printed layers out, every
// shape in the window's coordinates and nothing outside the frame. grad.tsx finds the messages and the grounds.

import { fbm, smooth, type Layer, type Screen } from "./grad-paint.ts";
import { SECTION_INKS, type Section } from "./grad-place.ts";
import { INK } from "./grad-specs.ts";

type Rect = { x: number; y: number; w: number; h: number };

/** An empty page's message: its box in the window, and the section the page is in. */
export type Anchor = { head: Rect; section: Section };

export type Empty = {
	name: string;
	rule: string;
	/** Its inks follow the section the page is in. */
	bySection?: boolean;
	print: (a: Anchor) => { frame: Rect; layers: Layer[] };
};

/** A tone in the message's own coordinates: (0, 0) is its top left, w and h its size. */
type Local = (u: number, v: number, w: number, h: number) => number;

const clamp = (v: number) => (v < 0 ? 0 : v > 1 ? 1 : v);

// ---------- Shapes, in the message's coordinates ----------

/** A soft ellipse round (cx, cy). */
const soft = (cx: number, cy: number, rx: number, ry: number, core = 0): Local => (u, v) => 1 - smooth(core, 1, Math.hypot((u - cx) / rx, (v - cy) / ry));

/** A hard disc, its tone running from `top` to `bottom`, edge antialiased. */
const sun = (cx: number, cy: number, r: number, top = 1, bottom = 0.5): Local => (u, v) => {
	const d = Math.hypot(u - cx, v - cy);
	return d > r + 0.5 ? 0 : (top + (bottom - top) * clamp((v - cy + r) / (2 * r))) * clamp(r + 0.5 - d);
};

/** A hard rectangle, its edges torn by `tear` px of noise when asked, turned `rot` degrees round its centre. */
const block = (x0: number, y0: number, x1: number, y1: number, tone: number, tear = 0, rot = 0, seed = 3): Local => (u, v) => {
	const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2, a = (rot * Math.PI) / 180;
	const du = u - cx, dv = v - cy;
	const p = cx + du * Math.cos(a) + dv * Math.sin(a), q = cy - du * Math.sin(a) + dv * Math.cos(a);
	const t = (s: number, k: number) => (tear ? (fbm(s / 9, k, seed, 3) - 0.5) * 2 * tear : 0);
	const e = Math.min(p - x0 - t(q, 1), x1 - p - t(q, 2), q - y0 - t(p, 3), y1 - q - t(p, 4));
	return clamp(e + 0.5) * tone;
};

/** The upper half of a disc sitting on the line v = cy. */
const half = (cx: number, cy: number, r: number, tone = 1): Local => (u, v) => (v > cy ? 0 : sun(cx, cy, r, tone, tone)(u, v, 0, 0));

/** A ring between radii r0 and r1. */
const ring = (cx: number, cy: number, r0: number, r1: number, tone = 1): Local => (u, v) => {
	const d = Math.hypot(u - cx, v - cy);
	return clamp(Math.min(d - r0, r1 - d) + 0.5) * tone;
};

const fadeOut = (cx: number, cy: number, r: number): Local => (u, v) => 1 - smooth(0, r, Math.hypot(u - cx, v - cy));

const mul = (...s: Local[]): Local => (u, v, w, h) => s.reduce((m, f) => m * f(u, v, w, h), 1);

// ---------- Placing a composition ----------

const grain = (amt = 0.9): Screen => ({ kind: "grain", amt });
const stip = (px = 1.2): Screen => ({ kind: "stipple", px });
const mezz = (px = 2): Screen => ({ kind: "mezz", px });
const dots = (cell: number, angle = 45, dot?: "round" | "diamond" | "ellipse" | "square"): Screen => ({ kind: "dots", cell, angle, dot });
const lines = (period: number, angle: number): Screen => ({ kind: "lines", period, angle });
const bayer = (n: 4 | 8, px: number): Screen => ({ kind: "bayer", n, px });
const spray = (px = 2.4): Screen => ({ kind: "spray", px });
const speck = (px = 1.3): Screen => ({ kind: "speckle", px });

type Ink = { ink: string; shape: Local; screen: Screen; k?: number; dx?: number; dy?: number; tooth?: number; fibres?: number };

/** A composition in the message's coordinates, its frame there too, placed on the message: no ink outside the frame
 * (each layer kept inside it before its misregistration, the frame grown by that). */
function place(a: Anchor, frame: (w: number, h: number) => Rect, inks: Ink[]) {
	const { x: hx, y: hy, w, h } = a.head;
	const f = frame(w, h);
	const reg = Math.max(0, ...inks.map((l) => Math.max(Math.abs(l.dx ?? 0), Math.abs(l.dy ?? 0))));
	const layers: Layer[] = inks.map((l) => ({
		...l,
		shape: (x, y) => {
			const u = x - hx, v = y - hy;
			return u < f.x || u > f.x + f.w || v < f.y || v > f.y + f.h ? 0 : clamp(l.shape(u, v, w, h));
		},
	}));
	return { frame: { x: hx + f.x - reg, y: hy + f.y - reg, w: f.w + 2 * reg, h: f.h + 2 * reg }, layers };
}

/** Far enough either side to run across any page: the page's edges cut it, not the rule. */
const WIDE = 4000;

const around = (cx: number, cy: number, rx: number, ry = rx): Rect => ({ x: cx - rx, y: cy - ry, w: 2 * rx, h: 2 * ry });

const I = INK;
const sec = (a: Anchor) => SECTION_INKS[a.section];

/** Numbered from 1; ?empty=N picks one. */
export const EMPTIES: Empty[] = [
	{
		name: "Soft bloom",
		rule: "one soft ember bloom, 600 by 280 px, centred on the message",
		print: (a) => place(a, (w, h) => around(w / 2, h / 2, 300, 140), [{ ink: I.ember, shape: (u, v, w, h) => soft(w / 2, h / 2, 300, 140, 0.15)(u, v, w, h), screen: grain() }]),
	},
	{
		name: "Printed sun",
		rule: "a hard halftone sun, 150 px across, rising behind the headline's first word",
		print: (a) => place(a, (_, h) => around(64, h / 2 - 30, 76), [{ ink: I.ember, shape: (u, v, _, h) => sun(64, h / 2 - 30, 75, 1, 0.45)(u, v, 0, 0), screen: dots(6, 45) }]),
	},
	{
		name: "Horizon",
		rule: "a ruled horizon 28 px under the message, right across the page, glowing down 240 px",
		print: (a) =>
			place(a, (_, h) => ({ x: -WIDE, y: h + 28, w: 2 * WIDE, h: 240 }), [
				{ ink: I.sun, shape: (_u, v, _w, h) => 1 - smooth(h + 28, h + 268, v), screen: lines(5, 0) },
				{ ink: I.ember, shape: (_u, v, _w, h) => 0.8 * (1 - smooth(h + 28, h + 140, v)), screen: lines(5, 0), dy: 2 },
			]),
	},
	{
		name: "Riso overprint",
		rule: "two discs, pink over aqua, 220 px across and 6 px off register, centred on the message",
		print: (a) =>
			place(a, (w, h) => ({ x: w / 2 - 152, y: h / 2 - 112, w: 304, h: 232 }), [
				{ ink: I.aqua, shape: (u, v, w, h) => sun(w / 2 + 40, h / 2 + 6, 110, 0.85, 0.85)(u, v, 0, 0), screen: grain(0.7), tooth: 0.05 },
				{ ink: I.pink, shape: (u, v, w, h) => sun(w / 2 - 40, h / 2, 110, 0.85, 0.85)(u, v, 0, 0), screen: grain(0.7), tooth: 0.05, dx: 6, dy: 4 },
			]),
	},
	{
		name: "Halftone field",
		rule: "a halftone dot field fading out 260 px from the headline's first letter",
		print: (a) => place(a, (_, h) => around(0, h / 2, 260), [{ ink: I.ember, shape: (u, v, _, h) => fadeOut(0, h / 2, 260)(u, v, 0, 0), screen: dots(8, 45) }]),
	},
	{
		name: "Print block",
		rule: "a stamped block of ink 28 px round the message, square cut, with drum tooth",
		print: (a) => place(a, (w, h) => ({ x: -28, y: -24, w: w + 56, h: h + 48 }), [{ ink: I.sun, shape: (u, v, w, h) => block(-28, -24, w + 28, h + 24, 0.8)(u, v, 0, 0), screen: grain(0.6), tooth: 0.07 }]),
	},
	{
		name: "Mezzotint glow",
		rule: "a mezzotint glow 560 px round, centred on the message",
		print: (a) => place(a, (w, h) => around(w / 2, h / 2, 280), [{ ink: I.ember, shape: (u, v, w, h) => soft(w / 2, h / 2, 280, 280, 0.1)(u, v, 0, 0), screen: mezz(1.8) }]),
	},
	{
		name: "Half sun on the line",
		rule: "a line-screen half sun, 260 px across, sitting on the message's baseline at its centre",
		print: (a) =>
			place(a, (w, h) => ({ x: w / 2 - 131, y: h - 127, w: 262, h: 133 }), [
				{ ink: I.red, shape: (u, v, w, h) => half(w / 2, h + 4, 130, 0.9)(u, v, 0, 0), screen: lines(4, 0) },
				{ ink: I.sun, shape: (u, v, w, h) => (v >= h + 4 && v <= h + 6 && Math.abs(u - w / 2) <= 131 ? 1 : 0), screen: grain(0.3) },
			]),
	},
	{
		name: "Spray cloud",
		rule: "a spray-paint cloud, 560 by 240 px, over the headline's top right",
		print: (a) =>
			place(a, (w) => around(Math.min(w, 420), -10, 280, 120), [
				{ ink: I.pink, shape: (u, v, w) => mul(soft(Math.min(w, 420), -10, 280, 120, 0.05), (p, q) => 0.55 + 0.45 * fbm((p - Math.min(w, 420)) / 70, q / 70, 11))(u, v, 0, 0), screen: spray(2.4) },
			]),
	},
	{
		name: "Torn paper",
		rule: "a strip of torn ochre paper behind the headline, 40 px past it each side, tilted 2 degrees",
		print: (a) =>
			place(a, (w, h) => ({ x: -60, y: -40, w: w + 120, h: h + 80 }), [
				{ ink: I.ochre, shape: (u, v, w, h) => block(-40, -16, w + 40, h + 16, 0.7, 6, -2)(u, v, 0, 0), screen: grain(0.5), fibres: 10 },
			]),
	},
	{
		name: "Section bloom",
		rule: "the soft bloom in the section's ink: agents teal, chat ember, runs purple, library pink, fleet blue",
		bySection: true,
		print: (a) => place(a, (w, h) => around(w / 2, h / 2, 300, 140), [{ ink: sec(a)[0], shape: (u, v, w, h) => soft(w / 2, h / 2, 300, 140, 0.15)(u, v, 0, 0), screen: grain() }]),
	},
	{
		name: "Section sun",
		rule: "the printed sun in the section's ink, behind the headline's first word",
		bySection: true,
		print: (a) => place(a, (_, h) => around(64, h / 2 - 30, 76), [{ ink: sec(a)[0], shape: (u, v, _, h) => sun(64, h / 2 - 30, 75, 1, 0.45)(u, v, 0, 0), screen: dots(6, 45) }]),
	},
	{
		name: "Marker stroke",
		rule: "one thick printed stroke under the message's last line, as wide as the message",
		print: (a) =>
			place(a, (w, h) => ({ x: -16, y: h - 20, w: w + 32, h: 34 }), [
				{ ink: I.sun, shape: (u, v, w, h) => block(-10, h - 13, w + 10, h + 7, 0.95, 3, -0.6, 7)(u, v, 0, 0), screen: grain(0.5), tooth: 0.1 },
			]),
	},
	{
		name: "Ripples",
		rule: "hard rings spreading 300 px from the headline's first letter, thinning as they go",
		print: (a) =>
			place(a, (_, h) => around(0, h / 2, 300), [
				{
					ink: I.teal,
					shape: (u, v, _, h) => {
						const d = Math.hypot(u, v - h / 2);
						const f = d / 26 - Math.floor(d / 26);
						return d > 300 ? 0 : clamp((0.5 - Math.abs(f - 0.5)) * 26 - 9) * (1 - smooth(60, 300, d));
					},
					screen: grain(0.4),
				},
			]),
	},
	{
		name: "Sunset steps",
		rule: "a stepped sunset under the message: sun, orange and pink in hard 18 px bands, 400 px wide",
		print: (a) =>
			place(a, (w, h) => ({ x: w / 2 - 200, y: h + 20, w: 400, h: 54 }), [
				{ ink: I.sun, shape: (u, v, w, h) => block(w / 2 - 200, h + 20, w / 2 + 200, h + 38, 0.9)(u, v, 0, 0), screen: grain(0.5) },
				{ ink: I.orange, shape: (u, v, w, h) => block(w / 2 - 170, h + 38, w / 2 + 170, h + 56, 0.9)(u, v, 0, 0), screen: grain(0.5) },
				{ ink: I.pink, shape: (u, v, w, h) => block(w / 2 - 140, h + 56, w / 2 + 140, h + 74, 0.9)(u, v, 0, 0), screen: grain(0.5) },
			]),
	},
	{
		name: "Dither moon",
		rule: "an ordered-dither moon, 200 px across, just past the headline's end",
		print: (a) => place(a, (w, h) => around(Math.min(w, 520) + 110, h / 2, 101), [{ ink: I.violet, shape: (u, v, w, h) => sun(Math.min(w, 520) + 110, h / 2, 100, 0.95, 0.35)(u, v, 0, 0), screen: bayer(8, 2) }]),
	},
	{
		name: "Arc",
		rule: "a stippled arc 70 px over the headline, 720 px long, like a rainbow's band",
		print: (a) =>
			place(a, (w) => ({ x: w / 2 - 360, y: -170, w: 720, h: 140 }), [
				{
					ink: I.purple,
					shape: (u, v, w) => {
						const cx = w / 2, cy = 900;
						const d = Math.hypot(u - cx, v - cy);
						return clamp(Math.min(d - (cy + 70), cy + 150 - d) / 18) * (1 - smooth(260, 360, Math.abs(u - cx)));
					},
					screen: stip(1.3),
				},
				{
					ink: I.sun,
					shape: (u, v, w) => {
						const cx = w / 2, cy = 900;
						const d = Math.hypot(u - cx, v - cy);
						return 0.9 * clamp(Math.min(d - (cy + 40), cy + 82 - d) / 14) * (1 - smooth(240, 340, Math.abs(u - cx)));
					},
					screen: stip(1.3),
				},
			]),
	},
	{
		name: "Confetti",
		rule: "flecks and paper fibres scattered in a 640 by 280 px oval round the message",
		print: (a) => place(a, (w, h) => around(w / 2, h / 2, 320, 140), [{ ink: I.ember, shape: (u, v, w, h) => 0.55 * soft(w / 2, h / 2, 320, 140, 0.3)(u, v, 0, 0), screen: speck(1.6), fibres: 6 }]),
	},
	{
		name: "Halo ring",
		rule: "a hard halftone ring, 260 px across, round the headline's first word",
		print: (a) => place(a, (_, h) => around(64, h / 2, 131), [{ ink: I.ember, shape: (u, v, _, h) => ring(64, h / 2, 104, 130, 0.9)(u, v, 0, 0), screen: dots(5, 15) }]),
	},
	{
		name: "Offset shadow",
		rule: "the message's block printed again 12 px down and right in a 45 degree line screen",
		print: (a) =>
			place(a, (w, h) => ({ x: -12, y: -8, w: w + 48, h: h + 40 }), [{ ink: I.ember, shape: (u, v, w, h) => block(-12, -8, w + 36, h + 32, 0.8)(u, v, 0, 0), screen: lines(5, 45) }]),
	},
	{
		name: "Two-ink bloom",
		rule: "a sunflower bloom with an ember core, 760 by 340 px, centred on the message",
		print: (a) =>
			place(a, (w, h) => around(w / 2, h / 2, 380, 170), [
				{ ink: I.sun, shape: (u, v, w, h) => soft(w / 2, h / 2, 380, 170, 0.1)(u, v, 0, 0), screen: grain() },
				{ ink: I.ember, shape: (u, v, w, h) => 0.85 * soft(w / 2, h / 2, 220, 100, 0.1)(u, v, 0, 0), screen: grain(), dx: 4, dy: 3 },
			]),
	},
	{
		name: "Pinned square",
		rule: "a square of coarse stipple, 120 px, tilted 8 degrees and pinned at the message's top right",
		print: (a) =>
			place(a, (w) => ({ x: Math.min(w, 520) - 10, y: -96, w: 140, h: 140 }), [
				{ ink: I.green, shape: (u, v, w) => block(Math.min(w, 520), -86, Math.min(w, 520) + 120, 34, 0.85, 0, 8)(u, v, 0, 0), screen: stip(2) },
			]),
	},
];

/** ?empty=N in the address, else the saved one, else the first. */
export function emptyFrom(search: string, stored: string | null, max: number): number {
	const ok = (v: string | null) => (v !== null && /^\d+$/.test(v) && Number(v) >= 1 && Number(v) <= max ? Number(v) : null);
	return ok(new URLSearchParams(search).get("empty")) ?? ok(stored) ?? 1;
}
