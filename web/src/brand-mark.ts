// The dinery mark ("Fleet"): a prompt chevron, you giving one instruction, and a stack of three cursor
// blocks, the agent here in front and the same agent on your other machines fading behind it.
// Drawn on a 100 unit canvas (ink box x 8..92, y 18..82), as filled paths only: no strokes, opacity or
// arcs, so every renderer draws it the same, including the iPhone icon script (scripts/ios-assets.py,
// which reads M L H V Q Z). The gaps between cursors are real cut-outs, so the mark sits on any ground.
//
// The drawing: chevron (14,40) (32,58) (14,76) at stroke 12, round caps and join; cursors 22 x 44,
// radius 4, the front one at (52,36), each further one 9 up and 9 right, 3 units of gap between them.
// Colours (docs/design/DESIGN.md, Brand): ground #0B0B0C; cursors Ink blue #1D3A6B at 100%, 55% and 28% on light
// grounds, and the light Ink blue #8FB3E8 at 100%, 60% and 30% on dark ones (the icon's tile among them); chevron
// white on dark grounds and #0B0B0C on light ones.

export const INK_BLUE = "#1D3A6B";
/** The cursors' blue on a dark ground, where Ink blue would sink into it. */
export const INK_BLUE_ON_DARK = "#8FB3E8";
export const GROUND = "#0B0B0C";
/** How much of the blue each cursor shows on a light ground: the agent here, then the machines behind it. */
export const FADE = [1, 0.55, 0.28] as const;
/** The same on a dark ground. */
export const FADE_ON_DARK = [1, 0.6, 0.3] as const;
/** The mark's ink box on its 100 unit canvas, as an SVG viewBox. */
export const MARK_BOX = "8 18 84 64";

const r2 = (n: number) => Math.round(n * 100) / 100;
const at = (cx: number, cy: number, r: number, deg: number): [number, number] => [cx + r * Math.cos((deg * Math.PI) / 180), cy + r * Math.sin((deg * Math.PI) / 180)];

/** A circular arc as quadratic segments of at most 45 degrees, from the current point. */
function arc(cx: number, cy: number, r: number, a0: number, a1: number): string {
	const n = Math.max(1, Math.ceil(Math.abs(a1 - a0) / 45));
	let d = "";
	for (let i = 0; i < n; i++) {
		const s0 = a0 + ((a1 - a0) * i) / n;
		const s1 = a0 + ((a1 - a0) * (i + 1)) / n;
		const [qx, qy] = at(cx, cy, r / Math.cos((((s1 - s0) / 2) * Math.PI) / 180), (s0 + s1) / 2);
		const [ex, ey] = at(cx, cy, r, s1);
		d += `Q${r2(qx)} ${r2(qy)} ${r2(ex)} ${r2(ey)}`;
	}
	return d;
}

type Pt = [number, number];
/** A chevron stroke p0 -> p1 -> p2 (turning right) as its filled outline: round caps, round outer corner. */
function chevron([p0, p1, p2]: [Pt, Pt, Pt], width: number): string {
	const h = width / 2;
	const unit = (a: Pt, b: Pt): Pt => {
		const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
		return [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
	};
	const d1 = unit(p0, p1);
	const d2 = unit(p1, p2);
	const o1: Pt = [d1[1], -d1[0]];
	const o2: Pt = [d2[1], -d2[0]];
	const off = (p: Pt, v: Pt, k: number): Pt => [p[0] + v[0] * k, p[1] + v[1] * k];
	const deg = (v: Pt) => (Math.atan2(v[1], v[0]) * 180) / Math.PI;
	// The inner corner, where the two inner edges meet.
	const p = off(p0, o1, -h);
	const q = off(p1, o2, -h);
	const t = ((q[0] - p[0]) * d2[1] - (q[1] - p[1]) * d2[0]) / (d1[0] * d2[1] - d1[1] * d2[0]);
	const inner = off(p, d1, t);
	const [a, b, c] = [off(p0, o1, h), off(p1, o1, h), off(p2, o2, h)];
	const pt = (v: Pt) => `${r2(v[0])} ${r2(v[1])}`;
	return `M${pt(a)}L${pt(b)}${arc(p1[0], p1[1], h, deg(o1), deg(o2))}L${pt(c)}${arc(p2[0], p2[1], h, deg(o2), deg(o2) + 180)}L${pt(inner)}L${pt(p)}${arc(p0[0], p0[1], h, deg(o1) + 180, deg(o1) + 360)}Z`;
}

type Box = [number, number, number, number];
function roundRect([x, y, w, h]: Box, r: number): string {
	return `M${x + r} ${y}H${x + w - r}${arc(x + w - r, y + r, r, -90, 0)}V${y + h - r}${arc(x + w - r, y + h - r, r, 0, 90)}H${x + r}${arc(x + r, y + h - r, r, 90, 180)}V${y + r}${arc(x + r, y + r, r, 180, 270)}Z`;
}
/** What shows of a cursor behind a nearer one: its box minus the nearer cursor grown by the gap (lower left). */
function behind([x, y, w, h]: Box, [cx, cy, cw]: Box, r: number, rc: number): string {
	const right = cx + cw;
	return `M${x} ${y + r}${arc(x + r, y + r, r, 180, 270)}H${x + w - r}${arc(x + w - r, y + r, r, -90, 0)}V${y + h - r}${arc(x + w - r, y + h - r, r, 0, 90)}H${right}V${cy + rc}${arc(right - rc, cy + rc, rc, 0, -90)}H${x}Z`;
}

const R = 4;
const GAP = 3;
const cursor = (i: number): Box => [52 + 9 * i, 36 - 9 * i, 22, 44];
const grow = ([x, y, w, h]: Box, g: number): Box => [x - g, y - g, w + 2 * g, h + 2 * g];

/** The mark's four parts as path data, back to front. */
export const MARK = {
	chevron: chevron([[14, 40], [32, 58], [14, 76]], 12),
	back: behind(cursor(2), grow(cursor(1), GAP), R, R + GAP),
	mid: behind(cursor(1), grow(cursor(0), GAP), R, R + GAP),
	front: roundRect(cursor(0), R),
};

/** The mark hinted for a 16 px tile: whole pixels; the cursors behind show as 1 px steps. */
export const MARK_16 = {
	chevron: ([[3, 5], [4, 6], [5, 7], [5, 8], [4, 9], [3, 10]] as const).map(([x, y]) => `M${x} ${y}H${x + 2}V${y + 1}H${x}Z`).join(""),
	back: "M10 4H13V5H10ZM12 5H13V10H12Z",
	mid: "M9 5H12V6H9ZM11 6H12V11H11Z",
	front: "M8 6H11V12H8Z",
};
/** The mark hinted for a 32 px tile: cursors 5 x 10 on whole pixels, 1 px gaps, 2 px steps. */
export const MARK_32 = {
	chevron: chevron([[7, 13], [12, 18], [7, 23]], 3),
	back: "M22 8H27V18H25V10H22Z",
	mid: "M19 11H24V21H22V13H19Z",
	front: "M16 14H21V24H16Z",
};

/** The favicons' fade: at 16 and 32 px a cursor behind is one or two pixels wide, so it needs more blue to show. */
export const FADE_HINTED = [1, 0.72, 0.46] as const;

/** A solid colour for each part on a known dark ground (the icon's tile): the light Ink blue cursors, faded ones
 * mixed toward the ground. */
export function markColours(ground: string, chevron: string, fade: readonly number[] = FADE_ON_DARK): Record<keyof typeof MARK, string> {
	const rgb = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
	const mix = (a: number) =>
		"#" +
		rgb(INK_BLUE_ON_DARK)
			.map((v, i) => Math.round(rgb(ground)[i] + (v - rgb(ground)[i]) * a).toString(16).padStart(2, "0"))
			.join("")
			.toUpperCase();
	return { chevron, back: mix(fade[2]), mid: mix(fade[1]), front: INK_BLUE_ON_DARK };
}
