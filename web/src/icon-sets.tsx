// The icon sets the demo can switch between (icon-switch.tsx picks one). Most sets draw the same skeleton: each icon
// is a few named parts on a 24 unit grid (filled bodies, cuts inside them, free lines, dots and at most one marble),
// and a set is one rule for printing those parts. The rest are drawn whole in their own grammar (pixels, Bauhaus
// shapes). Colours are classes styled in icons.css, so a theme only changes tokens.

import type { JSX } from "preact";

export const ICON_NAMES = [
	"chat",
	"agents",
	"workflows",
	"artifacts",
	"transcripts",
	"schedules",
	"hosts",
	"network",
	"github",
	"settings",
	"search",
	"bell",
	"plus",
	"folder",
	"moon",
	"sun",
	"contrast",
	"key",
	"cpu",
	"plug",
	"globe",
	"box",
	"users",
	"voice",
	"palette",
	"panel",
	"menu",
] as const;
export type IconName = (typeof ICON_NAMES)[number];

/** One icon's parts, on the 24 unit grid. */
export type Sk = {
	/** Bodies: closed shapes, filled in a solid set and outlined in a line set. */
	f?: string;
	/** The outline a line set draws for the bodies, when it is not the bodies' own edge. */
	e?: string;
	/** Detail lines inside the bodies: cut out of a solid body, drawn in a line set. */
	c?: string;
	/** Free lines: antennas, rays, pins, handles. */
	l?: string;
	/** Parts every set fills, outline or not (the dark half of the contrast disc). */
	s?: string;
	/** Dots inside the bodies: [cx, cy, r]. */
	d?: [number, number, number][];
	/** The one ember marble's centre: the live part. Nothing touches it. */
	m?: [number, number];
	/** A brand mark, printed whole and solid in every set. */
	brand?: string;
};

export const MARBLE = 2;
export const MOAT = 1.1;

const GITHUB =
	"M12 .3a12 12 0 0 0-3.8 23.4c.6.1.8-.3.8-.6v-2c-3.3.7-4-1.6-4-1.6-.6-1.4-1.4-1.8-1.4-1.8-1-.7.1-.7.1-.7 1.2 0 1.9 1.2 1.9 1.2 1 1.8 2.8 1.3 3.5 1 0-.8.4-1.3.7-1.6-2.7-.3-5.5-1.3-5.5-6 0-1.2.5-2.3 1.3-3.1-.2-.4-.6-1.6 0-3.2 0 0 1-.3 3.4 1.2a11.5 11.5 0 0 1 6 0c2.3-1.5 3.3-1.2 3.3-1.2.6 1.6.2 2.8 0 3.2.9.8 1.3 1.9 1.3 3.2 0 4.6-2.8 5.6-5.5 5.9.5.4.9 1 .9 2.2v3.3c0 .3.1.7.8.6A12 12 0 0 0 12 .3";

const pt = (r: number, a: number) => `${(12 + r * Math.cos(a)).toFixed(2)} ${(12 + r * Math.sin(a)).toFixed(2)}`;

/** A chunky gear: eight square teeth round a rim. */
const GEAR = (() => {
	const n = 8, ro = 10.4, ri = 7.6, step = (2 * Math.PI) / n, half = step * 0.24;
	let d = "";
	for (let i = 0; i < n; i++) {
		const a = i * step - Math.PI / 2;
		d += `${i ? "L" : "M"}${pt(ri, a - step / 2 + half * 0.5)}L${pt(ri, a - half)}L${pt(ro, a - half * 0.72)}L${pt(ro, a + half * 0.72)}L${pt(ri, a + half)}`;
	}
	return `${d}z`;
})();

const RAYS = Array.from({ length: 8 }, (_, i) => `M${pt(7.4, (i * Math.PI) / 4)}L${pt(9.8, (i * Math.PI) / 4)}`).join("");

const circle = (cx: number, cy: number, r: number) => `M${cx} ${cy - r}a${r} ${r} 0 1 1 0 ${2 * r}a${r} ${r} 0 1 1 0 ${-2 * r}z`;
const rrect = (x: number, y: number, w: number, h: number, r: number) =>
	`M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(h - 2 * r)}a${r} ${r} 0 0 1 ${r} ${-r}z`;

const SKELETON_PALETTE = "M12 3c5 0 9.2 3.5 9.2 7.8 0 2.7-2 4.4-4.4 4.4h-1.6c-1.1 0-1.8 1-1.3 2 .8 1.5-.2 3.3-2.1 3.3C7 20.5 2.8 16.6 2.8 11.8 2.8 6.9 7 3 12 3z";

export const SKELETON: Record<IconName, Sk> = {
	chat: { f: "M7 4h10a4 4 0 0 1 4 4v5a4 4 0 0 1-4 4h-5.5L7 20.5V17a4 4 0 0 1-4-4V8a4 4 0 0 1 4-4z", d: [[7.4, 10.5, 1.4], [11.2, 10.5, 1.4]], m: [16, 10.5] },
	agents: { f: rrect(4, 9, 16, 12, 4), d: [[9.4, 15, 1.5], [14.6, 15, 1.5]], l: "M12 9V7", m: [12, 4] },
	workflows: { f: rrect(3, 3, 7, 7, 2) + rrect(14, 14, 7, 7, 2), l: "M6.5 10v7.5H14", m: [6.5, 17.5] },
	artifacts: { f: "M7 2.5h7l5.5 5.5v11.5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2z", c: "M14 2.5V6a2 2 0 0 0 2 2h3.5M8.5 11.5h3.5", m: [14.3, 16.2] },
	transcripts: { f: rrect(4, 2.5, 16, 19, 3), c: "M11.4 7h5M11.4 11.5h5M12.6 16.6h3.8", d: [[8.5, 7, 1.35], [8.5, 11.5, 1.35]], m: [8.5, 16.6] },
	schedules: { f: rrect(2.5, 5, 19, 16, 2.5), c: "M2.5 9.5h19", l: "M8 2.5v3.5M16 2.5v3.5", d: [[6.8, 15.2, 1.4], [10.6, 15.2, 1.4]], m: [16.2, 15.2] },
	hosts: { f: rrect(3, 3, 18, 8, 2) + rrect(3, 13, 18, 8, 2), c: "M12 7h5.5M12 17h5.5", d: [[7, 7, 1.4]], m: [7, 17] },
	network: {
		f: circle(5, 18, 3) + circle(19, 18, 3),
		l: "M6.47 15.38L10.54 8.12M17.53 15.38L13.46 8.12M8 18h8",
		m: [12, 5.5],
	},
	github: { brand: GITHUB },
	settings: { f: GEAR, m: [12, 12] },
	search: { f: circle(10.5, 10.5, 7), l: "M16.2 16.2l4.6 4.6", m: [10.5, 10.5] },
	bell: { f: "M12 3a6 6 0 0 1 6 6v4l2.5 4h-17L6 13V9a6 6 0 0 1 6-6z", m: [12, 20.2] },
	plus: { f: "M10 4.5a2 2 0 0 1 4 0V10h5.5a2 2 0 0 1 0 4H14v5.5a2 2 0 0 1-4 0V14H4.5a2 2 0 0 1 0-4H10z", e: "M12 5v14M5 12h14" },
	folder: { f: "M3 7a2 2 0 0 1 2-2h4.6l2.2 2.5H19a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", c: "M3 11h18" },
	moon: { f: "M11 3.2A8.8 8.8 0 1 0 20.8 13A7 7 0 0 1 11 3.2z", m: [18.6, 5.4] },
	sun: { f: circle(12, 12, 4.4), l: RAYS },
	contrast: { s: "M12 3a9 9 0 0 1 0 18z", l: circle(12, 12, 9) },
	key: { f: circle(8, 8, 5.5), l: "M11.9 11.9l8.4 8.4M16.4 16.4l2.4-2.4M19 19l1.6-1.6", m: [8, 8] },
	cpu: { f: rrect(6, 6, 12, 12, 2.5), l: "M9.5 6V3M14.5 6V3M9.5 18v3M14.5 18v3M6 9.5H3M6 14.5H3M18 9.5h3M18 14.5h3", m: [12, 12] },
	plug: { f: "M6.5 8h11v3a5.5 5.5 0 0 1-11 0z", l: "M9.5 3v5M14.5 3v5M12 16.5V21" },
	globe: { f: circle(12, 12, 9.5), c: "M2.5 12h19M12 2.5c-2.7 2.5-4 5.6-4 9.5s1.3 7 4 9.5M12 2.5c2.7 2.5 4 5.6 4 9.5s-1.3 7-4 9.5" },
	box: { f: "M12 2.5l8.5 4.5v10L12 21.5 3.5 17V7z", c: "M3.5 7L12 11.5l8.5-4.5M12 11.5v10" },
	users: { f: circle(9, 7.5, 3.5) + "M2.5 20.5a6.5 6.5 0 0 1 13 0z", l: "M15.5 4.3a3.3 3.3 0 0 1 0 6.4M18 13.8c2.1.8 3.5 3 3.5 6.2" },
	voice: { l: "M4 10v4M8 7v10M12 4v16M16 8v8", m: [20, 12] },
	palette: {
		f: SKELETON_PALETTE,
		d: [[7.2, 12.2, 1.5], [9.4, 7.6, 1.5]],
		m: [15.3, 8],
	},
	panel: { f: rrect(3, 4, 18, 16, 3), c: "M9.5 4v16" },
	menu: { l: "M4 6.5h16M4 12h16M4 17.5h16" },
};

/** How one set prints a skeleton icon. `id` is unique per drawn icon, for its masks. */
export type Draw = (s: Sk, id: string) => JSX.Element;

const ROUND = { "stroke-linecap": "round", "stroke-linejoin": "round" } as const;

/** A mask that cuts the marble's moat (and, when `cut` is set, the cut lines and dots) out of what it covers. */
function Knock({ id, s, cut }: { id: string; s: Sk; cut?: number }) {
	return (
		<mask id={id} maskUnits="userSpaceOnUse" x="-4" y="-4" width="32" height="32">
			<rect x="-4" y="-4" width="32" height="32" fill="#fff" />
			{cut && s.c && <path d={s.c} fill="none" stroke="#000" stroke-width={cut} {...ROUND} />}
			{cut && s.d?.map(([x, y, r]) => <circle cx={x} cy={y} r={r} fill="#000" />)}
			{s.m && <circle cx={s.m[0]} cy={s.m[1]} r={MARBLE + MOAT} fill="#000" />}
		</mask>
	);
}

const Brand = ({ d, cls = "ik-k" }: { d: string; cls?: string }) => <path class={cls} d={d} transform="translate(1.5 1.5) scale(.875)" />;
const Marble = ({ s, cls = "ik-e", r = MARBLE, extra }: { s: Sk; cls?: string; r?: number; extra?: JSX.HTMLAttributes<SVGCircleElement> }) =>
	s.m ? <circle class={cls} cx={s.m[0]} cy={s.m[1]} r={r} {...extra} /> : null;

/** Solid ink bodies with their details cut out; free lines in ink; the ember marble in a paper moat. */
const solid: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} />;
	return (
		<>
			<Knock id={id} s={s} cut={1.6} />
			<g mask={`url(#${id})`}>
				{s.f && <path class="ik-k" d={s.f} fill-rule="evenodd" />}
				{s.s && <path class="ik-k" d={s.s} />}
				{s.l && <path class="ik-ks" d={s.l} stroke-width="2.5" {...ROUND} />}
			</g>
			<Marble s={s} />
		</>
	);
};

/** One chunky round line for everything; only the marble is filled. */
const line: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} />;
	const w = 2.25;
	return (
		<>
			<Knock id={id} s={s} />
			<g mask={`url(#${id})`}>
				{s.s && <path class="ik-k" d={s.s} />}
				<path class="ik-ks" d={`${s.e ?? s.f ?? ""}${s.c ?? ""}${s.l ?? ""}`} stroke-width={w} {...ROUND} />
				{s.d?.map(([x, y, r]) => <circle class="ik-k" cx={x} cy={y} r={r} />)}
			</g>
			<Marble s={s} />
		</>
	);
};

/** Paper bodies with an ink outline, each casting a hard ink shadow down and right, like the app's buttons; the
 * marble outlined, without a shadow. */
const sticker: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} />;
	const o = 1.5;
	return (
		<>
			<Knock id={id} s={s} />
			<g mask={`url(#${id})`}>
				<g transform={`translate(${o} ${o})`}>
					{s.f && <path class="ik-k" d={s.f} fill-rule="evenodd" stroke="currentColor" stroke-width="1.6" {...ROUND} />}
					{s.s && <path class="ik-k" d={s.s} />}
				</g>
				{s.f && <path class="ik-p ik-ks" d={s.f} fill-rule="evenodd" stroke-width="1.6" {...ROUND} />}
				{s.s && <path class="ik-k" d={s.s} />}
				{s.c && <path class="ik-ks" d={s.c} stroke-width="1.6" {...ROUND} />}
				{s.l && <path class="ik-ks" d={s.l} stroke-width="2" {...ROUND} />}
				{s.d?.map(([x, y, r]) => <circle class="ik-k" cx={x} cy={y} r={r - 0.15} />)}
			</g>
			<Marble s={s} extra={{ stroke: "currentColor", "stroke-width": 1.4 } as never} r={MARBLE - 0.2} />
		</>
	);
};

/** A rounded ink tile; the glyph inside a solid paper cut with its details in ink; the marble ember. */
const tile: Draw = (s, id) => {
	const t = "translate(12 12) scale(.64) translate(-12 -12)";
	return (
		<>
			<rect class="ik-k" x="1" y="1" width="22" height="22" rx="5.5" />
			<g transform={t}>
				{s.brand ? (
					<Brand d={s.brand} cls="ik-p" />
				) : (
					<>
						<Knock id={id} s={s} cut={2} />
						<g mask={`url(#${id})`}>
							{s.f && <path class="ik-p" d={s.f} fill-rule="evenodd" />}
							{s.s && <path class="ik-p" d={s.s} />}
							{s.l && <path class="ik-ps" d={s.l} stroke-width={s.s ? 2.4 : 3} {...ROUND} />}
						</g>
						<Marble s={s} r={MARBLE * 1.2} />
					</>
				)}
			</g>
		</>
	);
};

/** Plasticine: every part a teal toy pressed 1.3 deep (its darker underside shows below), details pressed in as
 * grooves; the marble an ember bead pressed the same way. */
const clay: Draw = (s, id) => {
	const deep = "translate(0 1.3)";
	if (s.brand)
		return (
			<>
				<g transform={deep}>
					<Brand d={s.brand} cls="ik-td" />
				</g>
				<Brand d={s.brand} cls="ik-t" />
			</>
		);
	const body = (fill: string, stroke: string) => (
		<>
			{s.f && <path class={fill} d={s.f} fill-rule="evenodd" />}
			{s.s && <path class={fill} d={s.s} />}
			{s.l && <path class={stroke} d={s.l} stroke-width="2.6" {...ROUND} />}
		</>
	);
	return (
		<>
			<Knock id={id} s={s} />
			<g mask={`url(#${id})`}>
				<g transform={deep}>{body("ik-td", "ik-tds")}</g>
				{body("ik-t", "ik-ts")}
				{s.c && <path class="ik-tds" d={s.c} stroke-width="1.5" {...ROUND} />}
				{s.d?.map(([x, y, r]) => <circle class="ik-td" cx={x} cy={y} r={r} />)}
			</g>
			{s.m && <circle class="ik-ed" cx={s.m[0]} cy={s.m[1] + 1.1} r={MARBLE} />}
			<Marble s={s} />
		</>
	);
};

/** Two inks of the wash: teal bodies with their details cut out, teal lines, the ember marble. No outline. */
const twoInk: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} cls="ik-t" />;
	return (
		<>
			<Knock id={id} s={s} cut={1.6} />
			<g mask={`url(#${id})`}>
				{s.f && <path class="ik-t" d={s.f} fill-rule="evenodd" />}
				{s.s && <path class="ik-t" d={s.s} />}
				{s.l && <path class="ik-ts" d={s.l} stroke-width="2.5" {...ROUND} />}
			</g>
			<Marble s={s} />
		</>
	);
};

/** A cartoon: pale teal bodies in a 1.6 round ink outline, details and lines in the same ink, the marble ember and
 * outlined too. */
const cartoon: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} />;
	return (
		<>
			<Knock id={id} s={s} />
			<g mask={`url(#${id})`}>
				{s.f && <path class="ik-tp" d={s.f} fill-rule="evenodd" stroke="currentColor" stroke-width="1.6" {...ROUND} />}
				{s.s && <path class="ik-k" d={s.s} />}
				{s.c && <path class="ik-ks" d={s.c} stroke-width="1.6" {...ROUND} />}
				{s.l && <path class="ik-ks" d={s.l} stroke-width="2.1" {...ROUND} />}
				{s.d?.map(([x, y, r]) => <circle class="ik-k" cx={x} cy={y} r={r} />)}
			</g>
			<Marble s={s} r={MARBLE - 0.1} extra={{ stroke: "currentColor", "stroke-width": 1.4 } as never} />
		</>
	);
};

/** Dipped: solid ink bodies dipped in teal, so below the 14 line everything is teal; details cut out; one ember
 * marble. */
const dipped: Draw = (s, id) => {
	if (s.brand)
		return (
			<>
				<clipPath id={`${id}u`}>
					<rect x="-2" y="-2" width="28" height="16" />
				</clipPath>
				<Brand d={s.brand} cls="ik-t" />
				<g clip-path={`url(#${id}u)`}>
					<Brand d={s.brand} />
				</g>
			</>
		);
	return (
		<>
			<clipPath id={`${id}u`}>
				<rect x="-2" y="-2" width="28" height="16" />
			</clipPath>
			<Knock id={id} s={s} cut={1.6} />
			<g mask={`url(#${id})`}>
				{s.f && <path class="ik-t" d={s.f} fill-rule="evenodd" />}
				{s.s && <path class="ik-t" d={s.s} />}
				{s.l && <path class="ik-ts" d={s.l} stroke-width="2.5" {...ROUND} />}
				<g clip-path={`url(#${id}u)`}>
					{s.f && <path class="ik-k" d={s.f} fill-rule="evenodd" />}
					{s.s && <path class="ik-k" d={s.s} />}
					{s.l && <path class="ik-ks" d={s.l} stroke-width="2.5" {...ROUND} />}
				</g>
			</g>
			<Marble s={s} />
		</>
	);
};

/** Hollow tubes: every line a 3.2 ink tube with a 1.2 paper core, cut open where it meets the marble's moat. */
const tubes: Draw = (s, id) => {
	if (s.brand) return <Brand d={s.brand} />;
	const d = `${s.e ?? s.f ?? ""}${s.c ?? ""}${s.l ?? ""}`;
	return (
		<>
			<Knock id={id} s={s} />
			<g mask={`url(#${id})`}>
				{s.s && <path class="ik-k" d={s.s} />}
				<path class="ik-ks" d={d} stroke-width="3.2" {...ROUND} />
				<path class="ik-ps" d={d} stroke-width="1.1" {...ROUND} />
				{s.d?.map(([x, y, r]) => <circle class="ik-k" cx={x} cy={y} r={r} />)}
			</g>
			<Marble s={s} />
		</>
	);
};

// ---------- Bauhaus: drawn whole from discs, half and quarter discs, squares and triangles ----------

/** One Bauhaus icon: ink shapes, teal shapes (laid first), ink inlays on the teal, and the ember disc, which cuts a
 * moat out of whatever it sits in. */
type Bau = { t?: string; k?: string; ti?: string; m?: [number, number] };
const BAU_R = 2.4;

const rect = (x: number, y: number, w: number, h: number, r = 1) => rrect(x, y, w, h, r);

const BAUHAUS: Record<IconName, Bau> = {
	chat: { k: rect(3, 4, 18, 11.5, 1.5), t: "M4.5 17h5l-5 4.5z", m: [16, 9.75] },
	agents: { t: rect(4, 9.5, 16, 11.5, 1.5), k: circle(9, 15.25, 1.9) + circle(15, 15.25, 1.9), m: [12, 4.4] },
	workflows: { k: rect(2.5, 2.5, 7, 7, 1), t: rect(14.5, 14.5, 7, 7, 1), m: [12, 12] },
	artifacts: { k: "M6 2.5h7.6v6.4h6.4V20.5a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-17a1 1 0 0 1 1-1z", t: "M15 2.5l5 5h-5z", m: [12.4, 15.2] },
	transcripts: { k: rect(4, 2.5, 16, 19, 1.5), ti: rect(7, 6, 10, 2.4, 0.5) + rect(7, 10.4, 10, 2.4, 0.5) + rect(12.6, 15.3, 4.4, 2.4, 0.5), m: [8.8, 16.5] },
	schedules: { t: rect(2.5, 5, 19, 4.6, 1), k: rect(2.5, 10.8, 19, 10.2, 1) + rect(6.6, 2.5, 2.4, 4.2, 0.6) + rect(15, 2.5, 2.4, 4.2, 0.6), m: [16.4, 15.9] },
	hosts: { t: rect(3, 13, 18, 8, 1), k: rect(3, 3, 18, 8, 1) + rect(11, 16, 7, 2, 0.5), ti: rect(11, 6, 7, 2, 0.5), m: [7, 17] },
	network: { k: circle(5, 18, 3.2) + "M12 11l3.6 6.2H8.4z", t: circle(19, 18, 3.2), m: [12, 5.4] },
	github: {},
	settings: { k: GEAR, m: [12, 12] },
	search: { t: circle(10.5, 10.5, 7.5), k: "M15.4 17.5l2.1-2.1 5 5-2.1 2.1z", m: [10.5, 10.5] },
	bell: { t: "M5 12.6a7 7 0 0 1 14 0z", k: rect(3.5, 13.8, 17, 3.2, 1), m: [12, 20.2] },
	plus: { k: rect(10, 3.5, 4, 17, 1), t: rect(3.5, 10, 5.2, 4, 1) + rect(15.3, 10, 5.2, 4, 1) },
	folder: { t: rect(3, 4.5, 7.5, 3.6, 1), k: rect(3, 9.2, 18, 11, 1.2) },
	moon: { k: "M11 3.2A8.8 8.8 0 1 0 20.8 13A7 7 0 0 1 11 3.2z", m: [18.6, 5.4] },
	sun: {
		t: circle(12, 12, 5),
		k: Array.from({ length: 8 }, (_, i) => circle(+(12 + 8.6 * Math.cos((i * Math.PI) / 4)).toFixed(2), +(12 + 8.6 * Math.sin((i * Math.PI) / 4)).toFixed(2), 1.4)).join(""),
	},
	contrast: { t: "M11.3 3a9 9 0 0 0 0 18z", k: "M12.7 3a9 9 0 0 1 0 18z" },
	key: { k: circle(8, 8, 5.6), t: "M11.7 13.8l2.1-2.1 8 8-2.1 2.1z", m: [8, 8] },
	cpu: {
		k: rect(6, 6, 12, 12, 1.5),
		t: [8.7, 13.7].map((x) => rect(x, 2.4, 1.6, 2.6, 0.4) + rect(x, 19, 1.6, 2.6, 0.4) + rect(2.4, x, 2.6, 1.6, 0.4) + rect(19, x, 2.6, 1.6, 0.4)).join(""),
		m: [12, 12],
	},
	plug: { k: "M6.5 8.5h11v2.5a5.5 5.5 0 0 1-11 0z", t: rect(8.5, 2.5, 2.2, 5, 0.5) + rect(13.3, 2.5, 2.2, 5, 0.5) + rect(10.9, 17.6, 2.2, 4, 0.5) },
	globe: { t: circle(12, 12, 9.5), k: "M12 2.5c-3 2.7-4.3 5.9-4.3 9.5s1.3 6.8 4.3 9.5c3-2.7 4.3-5.9 4.3-9.5S15 5.2 12 2.5z" },
	box: { t: "M12 3l7.6 4L12 11 4.4 7z", k: "M3.5 8.6l7.8 4.1v8.5l-7.8-4.1zM20.5 8.6l-7.8 4.1v8.5l7.8-4.1z" },
	users: { k: circle(9, 7.5, 3.5) + "M2.5 20.5a6.5 6.5 0 0 1 13 0z", t: circle(16.8, 6.6, 3) + "M17 13.6a5.5 5.5 0 0 1 4.5 5.4v1.5H17z" },
	voice: { k: rect(2.5, 10, 2, 4, 0.6) + rect(6.5, 7, 2, 10, 0.6) + rect(10.5, 4, 2, 16, 0.6), t: rect(14.5, 8, 2, 8, 0.6), m: [20, 12] },
	palette: { t: SKELETON_PALETTE, k: circle(7.2, 12.2, 1.6) + circle(9.4, 7.6, 1.6), m: [15.3, 8] },
	panel: { k: rect(3, 4, 5.5, 16, 1.5), t: rect(9.75, 4, 11.25, 16, 1.5) },
	menu: { k: rect(4, 5.2, 16, 2.6, 1) + rect(4, 16.2, 16, 2.6, 1), t: rect(4, 10.7, 16, 2.6, 1) },
};

const bauhaus = (n: IconName, id: string) => {
	if (n === "github") return <Brand d={GITHUB} />;
	const b = BAUHAUS[n];
	return (
		<>
			{b.m && (
				<mask id={id} maskUnits="userSpaceOnUse" x="-4" y="-4" width="32" height="32">
					<rect x="-4" y="-4" width="32" height="32" fill="#fff" />
					<circle cx={b.m[0]} cy={b.m[1]} r={BAU_R + MOAT} fill="#000" />
				</mask>
			)}
			<g mask={b.m ? `url(#${id})` : undefined}>
				{b.t && <path class="ik-t" d={b.t} />}
				{b.k && <path class="ik-k" d={b.k} />}
				{b.ti && <path class="ik-t" d={b.ti} />}
			</g>
			{b.m && <circle class="ik-e" cx={b.m[0]} cy={b.m[1]} r={BAU_R} />}
		</>
	);
};

export type IconSet = { name: string; rule: string; draw: (n: IconName, id: string) => JSX.Element };

const fromSkeleton = (draw: Draw) => (n: IconName, id: string) => draw(SKELETON[n], id);

export const ICON_SETS: IconSet[] = [
	{ name: "Marble", rule: "24 grid; solid ink bodies, details cut out 1.6 wide; one ember marble in a paper moat", draw: fromSkeleton(solid) },
	{ name: "Cartoon", rule: "24 grid; pale teal bodies in a 1.6 round ink outline, lines 2.1; the ember marble outlined too", draw: fromSkeleton(cartoon) },
	{ name: "Bauhaus", rule: "24 grid; only discs, squares, half discs and triangles; flat ink and teal, one ember disc; no lines", draw: bauhaus },
	{ name: "Clay", rule: "24 grid; teal plasticine parts pressed 1.3 deep, details pressed in as grooves; one ember bead", draw: fromSkeleton(clay) },
	{ name: "Sticker", rule: "24 grid; paper bodies, 1.6 ink outline, a hard ink shadow 1.5 down and right; ember marble, outlined", draw: fromSkeleton(sticker) },
	{ name: "Chunky line", rule: "24 grid; one 2.25 round ink line for everything; only the ember marble is filled", draw: fromSkeleton(line) },
	{ name: "Tiles", rule: "every icon a 22 unit ink tile, radius 5.5; the glyph cut inside in solid paper; the marble ember", draw: fromSkeleton(tile) },
	{ name: "Dipped", rule: "24 grid; solid bodies dipped in teal: ink above the 14 line, teal below; details cut out; ember marble", draw: fromSkeleton(dipped) },
	{ name: "Two ink", rule: "24 grid; only the wash's two inks: teal bodies with details cut out, one ember marble", draw: fromSkeleton(twoInk) },
	{ name: "Tubes", rule: "24 grid; every line a 3.2 hollow ink tube with a paper core, cut open at the ember marble", draw: fromSkeleton(tubes) },
];
