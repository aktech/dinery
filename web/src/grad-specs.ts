// The noisy gradients to choose from: printed fields for every surface (the sidebar, the page, the fleet card), in
// twelve families of ten. Riso inks by their press names; each treatment is a number and a short name.

import {
	band,
	blob,
	cloud,
	disc,
	edge,
	flat,
	hash,
	horizon,
	max,
	ramp,
	ribbon,
	scaleBy,
	slab,
	steps,
	times,
	vignette,
	type Layer,
	type Screen,
	type Shape,
} from "./grad-paint.ts";

export const INK = {
	ember: "#ff6b3d",
	pink: "#ff48b0",
	sun: "#ffb511",
	yellow: "#ffe800",
	teal: "#00838a",
	fed: "#3d5588",
	green: "#00a95c",
	purple: "#765ba7",
	aqua: "#5ec8e5",
	blue: "#0078bf",
	red: "#f15060",
	orange: "#ff6c2f",
	mint: "#82d8d5",
	coral: "#ff8e91",
	lake: "#235ba8",
	hunter: "#407060",
	burgundy: "#914e72",
	lime: "#e3ed55",
	violet: "#9d7ad2",
	oxblood: "#8c2f39",
	ochre: "#e0a840",
	rose: "#e86a7f",
	pine: "#2e5e4e",
	press: "#2a241b",
} as const;
const I = INK;

export type Treatment = {
	name: string;
	family: string;
	side: Layer[];
	/** The page panel's field, the same on every page or one per page. */
	main: Layer[] | ((view: string) => Layer[]);
	card?: Layer[];
};

const L = (ink: string, shape: Shape, screen: Screen, extra: Partial<Layer> = {}): Layer => ({ ink, shape, screen, ...extra });
const grain = (amt = 1, px?: number): Screen => ({ kind: "grain", amt, px });
const stip = (px = 1.2): Screen => ({ kind: "stipple", px });
const mezz = (px = 2): Screen => ({ kind: "mezz", px });
const dots = (cell: number, angle = 15, dot?: "round" | "diamond" | "ellipse" | "square"): Screen => ({ kind: "dots", cell, angle, dot });
const lines = (period: number, angle: number, wave?: number): Screen => ({ kind: "lines", period, angle, wave });
const hatch = (period: number, angle: number): Screen => ({ kind: "hatch", period, angle });
const rings = (period: number, cx: number, cy: number): Screen => ({ kind: "rings", period, cx, cy });
const bayer = (n: 4 | 8, px: number): Screen => ({ kind: "bayer", n, px });
const spray = (px = 2.6): Screen => ({ kind: "spray", px });
const speck = (px = 1.2): Screen => ({ kind: "speckle", px });

/** The sidebar's gap, between the nav and the fleet card: where most sidebar fields sit. */
const sideGap = () => blob(0.32, 0.7, 260, 200, { wob: 0.5, seed: 31 });

const fam = (family: string, list: Omit<Treatment, "family">[]): Treatment[] => list.map((t) => ({ ...t, family }));

// ---------- A. Clay grain: film grain over soft colour blobs ----------
const g = grain(1.05);
const clay = fam("Clay grain", [
	{
		name: "Ember bloom",
		main: [L(I.ember, blob(0.98, 0, 560, 440, { wob: 0.5 }), g), L(I.pink, blob(0.8, -0.06, 380, 300, { wob: 0.6, seed: 4 }), g), L(I.sun, blob(1.02, 0.42, 320, 280, { wob: 0.5, seed: 8 }), g)],
		side: [L(I.ember, sideGap(), g), L(I.sun, blob(0.9, 0.62, 200, 160), g)],
	},
	{
		name: "Fluoro dusk",
		main: [L(I.pink, blob(0.12, 1.05, 640, 420, { wob: 0.5 }), g), L(I.purple, blob(0.4, 1.12, 540, 300, { wob: 0.5, seed: 5 }), g), L(I.blue, blob(-0.04, 0.78, 300, 380), g, { k: 0.8 })],
		side: [L(I.purple, blob(0.5, 1.0, 300, 330), g), L(I.pink, blob(0.1, 0.72, 220, 180), g)],
	},
	{
		name: "Lagoon",
		main: [L(I.teal, blob(0, 0, 540, 420, { wob: 0.5 }), g), L(I.aqua, blob(0.24, -0.08, 520, 300, { seed: 6, wob: 0.5 }), g), L(I.lime, blob(-0.04, 0.36, 300, 260), g)],
		side: [L(I.aqua, sideGap(), g), L(I.teal, blob(0, 0.76, 200, 180), g)],
	},
	{
		name: "Marigold",
		main: [L(I.sun, blob(1.05, 0.5, 400, 720, { wob: 0.4 }), g), L(I.orange, blob(1.05, 0.22, 260, 380, { seed: 3, wob: 0.5 }), g)],
		side: [L(I.sun, sideGap(), g), L(I.orange, blob(0.9, 0.76, 180, 140), g)],
	},
	{
		name: "Mint tide",
		main: [L(I.mint, blob(0.85, 1.06, 820, 360, { wob: 0.5 }), g), L(I.lake, blob(1.05, 1.05, 420, 260, { seed: 2 }), g)],
		side: [L(I.mint, sideGap(), g), L(I.lake, blob(0.1, 0.8, 180, 150), g)],
	},
	{
		name: "Coral haze",
		main: [L(I.coral, blob(0.5, 0.5, 1100, 900, { core: 0.2 }), g, { k: 0.55 }), L(I.violet, blob(1, 0, 600, 420, { wob: 0.5 }), g)],
		side: [L(I.coral, flat(0.45), g), L(I.violet, sideGap(), g)],
	},
	{
		name: "Lime pop",
		main: [L(I.green, blob(0.5, -0.16, 900, 300, { wob: 0.4 }), g), L(I.yellow, blob(0.75, -0.04, 520, 260, { seed: 4 }), g)],
		side: [L(I.green, sideGap(), g), L(I.yellow, blob(0.6, 0.6, 200, 150), g)],
	},
	{
		name: "Red and blue",
		main: [L(I.red, blob(0, 1, 560, 420, { wob: 0.5 }), g), L(I.blue, blob(1, 0, 520, 400, { seed: 9, wob: 0.5 }), g)],
		side: [L(I.red, sideGap(), g), L(I.blue, blob(0.9, 0.6, 140, 120), g, { k: 0.7 })],
	},
	{
		name: "Ember and teal",
		main: [L(I.ember, blob(1, 1, 640, 460, { wob: 0.5 }), g), L(I.teal, blob(1, 0, 420, 330, { seed: 2, wob: 0.5 }), g)],
		side: [L(I.teal, blob(0.2, 0.7, 240, 200), g), L(I.ember, blob(0.9, 0.66, 200, 160), g)],
	},
	{
		name: "Ultraviolet",
		main: [L(I.purple, blob(0.55, -0.02, 780, 300, { wob: 0.4 }), g), L(I.pink, blob(0.78, 0.02, 420, 220, { seed: 8 }), g)],
		side: [L(I.purple, sideGap(), g), L(I.pink, blob(0.6, 0.6, 180, 140), g)],
	},
]);

// ---------- B. Stipple: a frequency screen, one ink fading out ----------
const stipple = fam("Stipple", [
	{ name: "Ember stipple", main: [L(I.ember, blob(1, 0, 580, 440, { wob: 0.6 }), stip())], side: [L(I.ember, sideGap(), stip())] },
	{ name: "Teal edge stipple", main: [L(I.teal, edge("right", 360, 180), stip())], side: [L(I.teal, edge("bottom", 420, 90), stip())] },
	{ name: "Federal sky", main: [L(I.fed, edge("top", 300, 160), stip(1.4))], side: [L(I.fed, sideGap(), stip(1.4))] },
	{ name: "Pink horizon stipple", main: [L(I.pink, horizon(0.5, 1, 110), stip())], side: [L(I.pink, horizon(0.45, 0.95, 60), stip())] },
	{ name: "Green diagonal", main: [L(I.green, band(0.72, 0.3, -35, 380, 140), stip(1.3))], side: [L(I.green, band(0.5, 0.7, -35, 200, 80), stip(1.3))] },
	{ name: "Purple cloud", main: [L(I.purple, times(cloud(200, 0.42, 0.72), blob(0.8, 0.3, 760, 620)), stip())], side: [L(I.purple, times(cloud(160, 0.4, 0.7, 5), sideGap()), stip())] },
	{ name: "Sunflower column", main: [L(I.sun, edge("right", 440, 120), stip(1.5))], side: [L(I.sun, ramp(90, 0.15, 1), stip(1.5), { k: 0.85 })] },
	{ name: "Oxblood coarse", main: [L(I.oxblood, blob(1, 1, 620, 480, { wob: 0.6 }), stip(2.2))], side: [L(I.oxblood, sideGap(), stip(2.2))] },
	{ name: "Pink and blue stipple", main: [L(I.pink, horizon(0.4, 1.05, 80), stip()), L(I.blue, edge("top", 360, 120), stip(), { k: 0.8 })], side: [L(I.pink, horizon(0.5, 1), stip()), L(I.blue, edge("top", 380), stip(), { k: 0.8 })] },
	{ name: "Aqua coarse stipple", main: [L(I.aqua, blob(0, 1, 640, 500, { wob: 0.6 }), stip(2.2)), L(I.aqua, blob(1, 0.1, 300, 260, { wob: 0.6, seed: 4 }), stip(2.2), { k: 0.7 })], side: [L(I.aqua, sideGap(), stip(2.2))] },
]);

// ---------- C. Mezzotint: a rocked plate, clumped worms of ink ----------
const mezzo = fam("Mezzotint", [
	{ name: "Teal mezzotint", main: [L(I.teal, blob(1, 0, 620, 460, { wob: 0.6 }), mezz(2))], side: [L(I.teal, sideGap(), mezz(2))] },
	{ name: "Ember mezzotint", main: [L(I.ember, blob(0, 1, 660, 460, { wob: 0.6 }), mezz(1.6))], side: [L(I.ember, sideGap(), mezz(1.6))] },
	{ name: "Federal mezzotint", main: [L(I.fed, edge("top", 320, 180), mezz(2.4))], side: [L(I.fed, edge("bottom", 380, 100), mezz(2.4))] },
	{ name: "Burgundy plate", main: [L(I.burgundy, blob(1, 1, 720, 520, { wob: 0.8 }), mezz(3))], side: [L(I.burgundy, sideGap(), mezz(3))] },
	{ name: "Hunter mezzotint", main: [L(I.hunter, horizon(0.5, 1.05, 130), mezz(2))], side: [L(I.hunter, horizon(0.5, 1.0, 60), mezz(2))] },
	{ name: "Sunflower mezzotint", main: [L(I.sun, blob(0.85, 0.12, 720, 520, { wob: 0.6 }), mezz(1.5))], side: [L(I.sun, sideGap(), mezz(1.5))] },
	{ name: "Pink mezzotint band", main: [L(I.pink, band(0.6, 0.85, 12, 360, 180), mezz(2))], side: [L(I.pink, band(0.5, 0.68, 12, 220, 80), mezz(2))] },
	{ name: "Lake over pink mezzotint", main: [L(I.lake, blob(1, 0, 560, 420, { wob: 0.6 }), mezz(2), { k: 0.8 }), L(I.pink, blob(0.92, 0.22, 420, 320, { seed: 6, wob: 0.6 }), mezz(2), { dx: 4, dy: 3 })], side: [L(I.pink, sideGap(), mezz(2)), L(I.lake, blob(0.1, 0.62, 160, 130), mezz(2))] },
	{ name: "Ochre ground", main: [L(I.ochre, max(flat(0.16), ramp(35, 0.5, 1.1)), mezz(1.6))], side: [L(I.ochre, max(flat(0.16), sideGap()), mezz(1.6))] },
	{ name: "Purple vignette", main: [L(I.purple, vignette(0.72, 0.74, 0.45), mezz(2))], side: [L(I.purple, edge("left", 60, 30), mezz(2), { k: 0.8 })] },
]);

// ---------- D. Halftone: amplitude dots on a rotated screen ----------
const halftone = fam("Halftone", [
	{ name: "Teal coarse dots", main: [L(I.teal, blob(1, 0, 660, 500, { wob: 0.4 }), dots(9, 15))], side: [L(I.teal, sideGap(), dots(9, 15))] },
	{ name: "Ember fine dots", main: [L(I.ember, blob(0, 1, 640, 480, { wob: 0.4 }), dots(5, 45))], side: [L(I.ember, sideGap(), dots(5, 45))] },
	{ name: "Pink diamonds", main: [L(I.pink, edge("right", 440, 140), dots(8, 30, "diamond"))], side: [L(I.pink, sideGap(), dots(8, 30, "diamond"))] },
	{ name: "Federal ellipses", main: [L(I.fed, edge("top", 340, 100), dots(7, 60, "ellipse"))], side: [L(I.fed, sideGap(), dots(7, 60, "ellipse"))] },
	{ name: "Sunflower big dots", main: [L(I.sun, blob(0.92, 0.92, 640, 620), dots(14, 20))], side: [L(I.sun, sideGap(), dots(12, 20))] },
	{ name: "Green squares", main: [L(I.green, band(0.62, 0.4, -30, 440, 100), dots(7, 45, "square"))], side: [L(I.green, band(0.5, 0.7, -30, 220), dots(7, 45, "square"))] },
	{ name: "Pink and aqua screens", main: [L(I.pink, blob(1, 0, 620, 440, { wob: 0.4 }), dots(6, 15)), L(I.aqua, blob(0.86, 0.12, 560, 420, { seed: 5, wob: 0.4 }), dots(6, 75))], side: [L(I.pink, sideGap(), dots(6, 15)), L(I.aqua, blob(0.5, 0.75, 220, 180), dots(6, 75))] },
	{ name: "Purple and orange screens", main: [L(I.purple, horizon(0.55, 1.05, 100), dots(8, 75)), L(I.orange, blob(0.2, 1, 520, 360), dots(8, 15))], side: [L(I.orange, sideGap(), dots(8, 15)), L(I.purple, horizon(0.6, 1), dots(8, 75))] },
	{ name: "Halftone red sun", main: [L(I.red, disc(0.84, 0.3, 180, 1, 0.3), dots(6, 45)), L(I.sun, blob(0.84, 0.3, 360, 360), dots(6, 15), { k: 0.7 })], side: [L(I.red, disc(0.5, 0.68, 70, 1, 0.3), dots(5, 45)), L(I.sun, blob(0.5, 0.68, 150), dots(5, 15), { k: 0.7 })] },
	{ name: "Blue dot field", main: [L(I.blue, ramp(40, 0.25, 1.1), dots(10, 15), { k: 0.7 })], side: [L(I.blue, ramp(90, 0.3, 1.2), dots(10, 15), { k: 0.7 })] },
]);

// ---------- E. Line screens: ruled, crossed and engraved ----------
const lined = fam("Line screen", [
	{ name: "Ember 45 rule", main: [L(I.ember, blob(1, 1, 660, 500, { wob: 0.4 }), lines(6, 45))], side: [L(I.ember, sideGap(), lines(6, 45))] },
	{ name: "Teal slant rule", main: [L(I.teal, edge("right", 420, 160), lines(5, -62))], side: [L(I.teal, sideGap(), lines(5, -62))] },
	{ name: "Ruled ochre", main: [L(I.ochre, edge("top", 320, 140), lines(6, 0))], side: [L(I.ochre, sideGap(), lines(6, 0))] },
	{ name: "Pink engraving", main: [L(I.pink, blob(0, 1, 640, 480, { wob: 0.5 }), lines(5, -20, 2.5))], side: [L(I.pink, sideGap(), lines(5, -20, 2.5))] },
	{ name: "Federal crosshatch", main: [L(I.fed, blob(1, 0, 620, 480, { wob: 0.5 }), hatch(6, 45))], side: [L(I.fed, sideGap(), hatch(6, 45))] },
	{ name: "Green rings", main: [L(I.green, blob(1, 1, 700, 560), rings(7, 1180, 900))], side: [L(I.green, sideGap(), rings(6, 80, 640))] },
	{ name: "Pink and blue plaid", main: [L(I.pink, blob(1, 0, 620, 460), lines(7, 30)), L(I.blue, blob(0.86, 0.2, 520, 400, { seed: 3 }), lines(7, -60), { k: 0.8 })], side: [L(I.pink, sideGap(), lines(7, 30)), L(I.blue, blob(0.5, 0.75, 200, 160), lines(7, -60), { k: 0.8 })] },
	{ name: "Purple waves", main: [L(I.purple, max(ribbon(0.8, 60, 160, 1, 160), edge("bottom", 200)), lines(5, 0, 4))], side: [L(I.purple, horizon(0.55, 1, 60), lines(5, 0, 4))] },
	{ name: "Sunflower rays", main: [L(I.sun, horizon(0.35, 1.05, 60), lines(6, 72))], side: [L(I.sun, horizon(0.45, 1), lines(6, 72))] },
	{ name: "Red and teal crossing", main: [L(I.red, blob(1, 0, 560, 440, { wob: 0.4 }), lines(6, 30)), L(I.teal, blob(0, 1, 560, 440, { seed: 7, wob: 0.4 }), lines(6, -30))], side: [L(I.red, sideGap(), lines(6, 30)), L(I.teal, blob(0.1, 0.85, 160), lines(6, -30))] },
]);

// ---------- F. Ordered dither: Bayer bands ----------
const dither = fam("Ordered dither", [
	{ name: "Ember dither sky", main: [L(I.ember, edge("top", 380, 120), bayer(8, 2))], side: [L(I.ember, sideGap(), bayer(8, 2))] },
	{ name: "Teal dither horizon", main: [L(I.teal, horizon(0.5, 1, 100), bayer(4, 3))], side: [L(I.teal, horizon(0.55, 1), bayer(4, 3))] },
	{ name: "Pink fine dither", main: [L(I.pink, blob(1, 0, 640, 480, { wob: 0.5 }), bayer(8, 1))], side: [L(I.pink, sideGap(), bayer(8, 1))] },
	{
		name: "Stepped sunset dither",
		main: [L(I.sun, steps(horizon(0.35, 1, 0), 6), bayer(4, 2)), L(I.orange, steps(horizon(0.6, 1.05, 0), 5), bayer(4, 2)), L(I.pink, steps(horizon(0.82, 1.1, 0), 4), bayer(4, 2))],
		side: [L(I.sun, steps(horizon(0.45, 1), 6), bayer(4, 2)), L(I.pink, steps(horizon(0.75, 1.1), 4), bayer(4, 2))],
	},
	{ name: "Federal dither corner", main: [L(I.fed, blob(1, 1, 680, 520), bayer(8, 2))], side: [L(I.fed, sideGap(), bayer(8, 2))] },
	{ name: "Green fat pixels", main: [L(I.green, ramp(20, 0.45, 1.1), bayer(4, 4), { k: 0.8 })], side: [L(I.green, sideGap(), bayer(4, 4))] },
	{ name: "Purple dither", main: [L(I.purple, blob(0, 0, 620, 500, { wob: 0.4 }), bayer(4, 3))], side: [L(I.purple, edge("bottom", 400), bayer(4, 3))] },
	{ name: "Pink and aqua dither", main: [L(I.pink, blob(1, 0, 560, 440), bayer(8, 2)), L(I.aqua, blob(0, 1, 560, 440), bayer(8, 2))], side: [L(I.pink, sideGap(), bayer(8, 2)), L(I.aqua, blob(0.2, 0.85, 160), bayer(8, 2))] },
	{ name: "Sunflower dither band", main: [L(I.sun, band(0.5, 0.78, -8, 380, 60), bayer(8, 2))], side: [L(I.sun, band(0.5, 0.7, -8, 260), bayer(8, 2))] },
	{ name: "Lake vignette dither", main: [L(I.lake, vignette(0.6, 0.64), bayer(8, 2))], side: [L(I.lake, edge("left", 110, 30), bayer(8, 2))] },
]);

// ---------- G. Riso overprint: two and three inks, off register ----------
const t1 = { tooth: 0.06 };
const overprint = fam("Riso overprint", [
	{ name: "Pink over blue discs", main: [L(I.blue, disc(0.78, 0.28, 210, 1, 0.55), grain(0.7), { ...t1, k: 0.85 }), L(I.pink, disc(0.88, 0.4, 170, 1, 0.55), grain(0.7), { ...t1, dx: 6, dy: 4 })], side: [L(I.blue, disc(0.4, 0.66, 80), grain(0.7), t1), L(I.pink, disc(0.62, 0.72, 64), grain(0.7), { ...t1, dx: 4, dy: 3 })] },
	{ name: "Sunflower over teal slabs", main: [L(I.teal, slab(0.82, 0.5, -60, 180, 1, 0.3), stip(1.2), t1), L(I.sun, slab(0.9, 0.5, -60, 200, 0.9, 0.3), stip(1.2), { ...t1, dx: 5, dy: -3 })], side: [L(I.teal, slab(0.5, 0.7, -60, 70), stip(1.2), t1), L(I.sun, slab(0.7, 0.7, -60, 70), stip(1.2), { ...t1, dx: 4 })] },
	{ name: "Three ink bloom", main: [L(I.pink, blob(0.92, 0.12, 360, 300), grain(0.9), t1), L(I.sun, blob(0.78, 0.22, 360, 300, { seed: 4 }), grain(0.9), { ...t1, dx: 5 }), L(I.aqua, blob(1, 0.36, 360, 300, { seed: 8 }), grain(0.9), { ...t1, dy: 5 })], side: [L(I.pink, blob(0.3, 0.68, 150), grain(0.9), t1), L(I.sun, blob(0.6, 0.72, 150), grain(0.9), { ...t1, dx: 4 }), L(I.aqua, blob(0.4, 0.82, 140), grain(0.9), { ...t1, dy: 4 })] },
	{ name: "Ember over federal", main: [L(I.fed, blob(1, 1, 560, 420, { wob: 0.5 }), stip(), { ...t1, k: 0.8 }), L(I.ember, blob(0.88, 0.9, 520, 380, { wob: 0.5, seed: 4 }), stip(), { ...t1, dx: -6, dy: -4 })], side: [L(I.fed, sideGap(), stip(), { ...t1, k: 0.8 }), L(I.ember, blob(0.5, 0.66, 200, 160), stip(), { ...t1, dx: 5 })] },
	{ name: "Green over pink", main: [L(I.pink, slab(0.86, 0.2, 20, 220, 1, 0.5), grain(0.8), t1), L(I.green, slab(0.8, 0.32, 20, 120, 0.9, 0.4), grain(0.8), { ...t1, dx: 6, dy: 6 })], side: [L(I.pink, slab(0.5, 0.66, 20, 90), grain(0.8), t1), L(I.green, slab(0.5, 0.74, 20, 50), grain(0.8), { ...t1, dx: 4, dy: 4 })] },
	{ name: "Orange over purple discs", main: [L(I.purple, disc(0.22, 0.9, 260, 0.9, 0.5), dots(5, 75), t1), L(I.orange, disc(0.32, 0.8, 200, 1, 0.5), dots(5, 15), { ...t1, dx: 5, dy: 5 })], side: [L(I.purple, disc(0.36, 0.66, 80), dots(5, 75), t1), L(I.orange, disc(0.6, 0.73, 62), dots(5, 15), { ...t1, dx: 3, dy: 3 })] },
	{ name: "Red over aqua", main: [L(I.aqua, edge("right", 360, 160), stip(1.4), t1), L(I.red, blob(1, 0.2, 340, 420, { wob: 0.6 }), stip(1.4), { ...t1, dx: -5 })], side: [L(I.aqua, sideGap(), stip(1.4), t1), L(I.red, blob(0.66, 0.62, 140), stip(1.4), { ...t1, dx: 4 })] },
	{ name: "Coral over lake", main: [L(I.lake, edge("top", 260, 160), grain(0.9), { ...t1, k: 0.75 }), L(I.coral, edge("top", 200, 200, 12), grain(0.9), { ...t1, dy: 7 })], side: [L(I.lake, sideGap(), grain(0.9), { ...t1, k: 0.75 }), L(I.coral, blob(0.5, 0.64, 200, 140), grain(0.9), { ...t1, dy: 5 })] },
	{ name: "Yellow pink blue", main: [L(I.yellow, disc(0.7, 0.3, 230, 1, 0.7), grain(0.7), t1), L(I.pink, disc(0.8, 0.36, 200, 1, 0.5), grain(0.7), { ...t1, dx: 4 }), L(I.blue, disc(0.9, 0.24, 160, 1, 0.5), grain(0.7), { ...t1, dy: 4, k: 0.8 })], side: [L(I.yellow, disc(0.35, 0.66, 80), grain(0.7), t1), L(I.pink, disc(0.6, 0.7, 70), grain(0.7), t1), L(I.blue, disc(0.45, 0.78, 54), grain(0.7), { ...t1, k: 0.8 })] },
	{ name: "Mint over burgundy", main: [L(I.burgundy, horizon(0.62, 1.05, 140), grain(0.9), { ...t1, k: 0.85 }), L(I.mint, horizon(0.5, 0.96, 160, 11), grain(0.9), { ...t1, dy: -8 })], side: [L(I.burgundy, horizon(0.64, 1), grain(0.9), { ...t1, k: 0.85 }), L(I.mint, horizon(0.52, 0.95), grain(0.9), { ...t1, dy: -6 })] },
]);

// ---------- H. Paper fibre and speckle ----------
const fibre = fam("Fibre and speckle", [
	{ name: "Ember fleck", main: [L(I.ember, max(flat(0.02), blob(1, 0, 540, 420, { wob: 0.6 })), speck(), { fibres: 4 })], side: [L(I.ember, max(flat(0.02), sideGap()), speck(), { fibres: 4 })] },
	{ name: "Blue fibre", main: [L(I.blue, max(flat(0.012), edge("bottom", 300, 120)), speck(1.1), { fibres: 10 })], side: [L(I.blue, max(flat(0.012), sideGap()), speck(1.1), { fibres: 10 })] },
	{ name: "Pink confetti", main: [L(I.pink, max(flat(0.02), blob(0, 1, 560, 460)), speck(1.8))], side: [L(I.pink, max(flat(0.02), sideGap()), speck(1.8))] },
	{ name: "Green flecks", main: [L(I.green, max(flat(0.015), edge("right", 340, 140)), speck(1.4), { fibres: 5 })], side: [L(I.green, max(flat(0.015), sideGap()), speck(1.4), { fibres: 5 })] },
	{ name: "Kraft", main: [L(I.ochre, max(flat(0.13), ramp(30, 0.5, 1.15)), grain(0.5), { fibres: 12 }), L(I.press, flat(0.01), speck(1.1))], side: [L(I.ochre, max(flat(0.16), sideGap()), grain(0.5), { fibres: 12 }), L(I.press, flat(0.01), speck(1.1))] },
	{ name: "Teal fibre corner", main: [L(I.teal, blob(1, 1, 560, 440, { wob: 0.6 }), speck(1.2), { fibres: 8 })], side: [L(I.teal, sideGap(), speck(1.2), { fibres: 8 })] },
	{ name: "Purple speckle band", main: [L(I.purple, band(0.5, 0.06, 4, 260, 120), speck(1.3), { fibres: 3 })], side: [L(I.purple, band(0.5, 0.7, 4, 200), speck(1.3), { fibres: 3 })] },
	{ name: "Pink and teal flecks", main: [L(I.pink, max(flat(0.02), blob(1, 0, 480, 380)), speck(1.4)), L(I.teal, max(flat(0.012), blob(0, 1, 480, 380)), speck(1.4))], side: [L(I.pink, max(flat(0.02), sideGap()), speck(1.4)), L(I.teal, flat(0.012), speck(1.4))] },
	{ name: "Newsprint", main: [L(I.press, flat(0.012), speck(1.1)), L(I.ember, blob(1, 0, 480, 380, { wob: 0.6 }), speck(1.1), { fibres: 4 })], side: [L(I.press, flat(0.012), speck(1.1)), L(I.ember, sideGap(), speck(1.1), { fibres: 4 })] },
	{ name: "Sunflower fibres", main: [L(I.sun, max(flat(0.05), blob(0.9, 0.1, 620, 460)), speck(1.2), { fibres: 14 })], side: [L(I.sun, max(flat(0.05), sideGap()), speck(1.2), { fibres: 14 })] },
]);


// ---------- I. Aurora bands ----------
const aurora = fam("Aurora", [
	{ name: "Northern green", main: [L(I.green, ribbon(0.18, 70, 190, 0.5, 120), grain()), L(I.teal, ribbon(0.3, 60, 150, 2.2, 90, 17), grain(), { k: 0.8 })], side: [L(I.green, ribbon(0.68, 30, 60, 0.5, 70), grain()), L(I.teal, ribbon(0.75, 24, 50, 2, 50, 17), grain(), { k: 0.8 })] },
	{ name: "Pink aurora stipple", main: [L(I.pink, ribbon(0.2, 80, 220, 1.4, 130), stip())], side: [L(I.pink, ribbon(0.7, 40, 70, 1.4, 70), stip())] },
	{ name: "Aqua and violet ribbons", main: [L(I.aqua, ribbon(0.16, 60, 170, 0, 100), lines(4, 90)), L(I.violet, ribbon(0.3, 70, 210, 2.6, 110, 23), lines(4, 90))], side: [L(I.aqua, ribbon(0.66, 30, 60, 0, 60), lines(4, 90)), L(I.violet, ribbon(0.76, 30, 70, 2.6, 60, 23), lines(4, 90))] },
	{ name: "Aurora mezzotint", main: [L(I.purple, ribbon(0.22, 80, 200, 0.8, 120), mezz(1.8)), L(I.green, ribbon(0.14, 50, 160, 3, 90, 29), mezz(1.8))], side: [L(I.purple, ribbon(0.7, 40, 70, 0.8, 70), mezz(1.8)), L(I.green, ribbon(0.62, 30, 60, 3, 60, 29), mezz(1.8))] },
	{ name: "Aurora halftone", main: [L(I.teal, ribbon(0.2, 70, 200, 1.8, 120), dots(6, 15)), L(I.pink, ribbon(0.32, 60, 180, 0.2, 90, 31), dots(6, 75))], side: [L(I.teal, ribbon(0.7, 30, 60, 1.8, 60), dots(6, 15)), L(I.pink, ribbon(0.78, 30, 60, 0.2, 50, 31), dots(6, 75))] },
	{ name: "Sunflower aurora", main: [L(I.sun, ribbon(0.82, 70, 210, 1, 140), grain()), L(I.orange, ribbon(0.9, 50, 170, 2.4, 90, 37), grain(), { k: 0.8 })], side: [L(I.sun, ribbon(0.7, 40, 70, 1, 80), grain()), L(I.orange, ribbon(0.78, 30, 60, 2.4, 60, 37), grain(), { k: 0.8 })] },
	{ name: "Blue aurora dither", main: [L(I.blue, ribbon(0.2, 70, 190, 2, 130), bayer(8, 2), { k: 0.8 }), L(I.aqua, ribbon(0.3, 60, 160, 0.4, 90, 41), bayer(8, 2))], side: [L(I.aqua, ribbon(0.7, 40, 60, 2, 70), bayer(8, 2))] },
	{ name: "Coral aurora spray", main: [L(I.coral, ribbon(0.24, 80, 220, 1.2, 140), spray()), L(I.violet, ribbon(0.12, 50, 170, 3.1, 80, 43), spray())], side: [L(I.coral, ribbon(0.7, 40, 70, 1.2, 70), spray())] },
	{ name: "Faint aurora", main: [L(I.mint, ribbon(0.3, 140, 260, 0.6, 260), grain(0.9), { k: 0.6 }), L(I.violet, ribbon(0.6, 120, 240, 2.2, 220, 47), grain(0.9), { k: 0.5 })], side: [L(I.mint, ribbon(0.4, 80, 90, 0.6, 160), grain(0.9), { k: 0.6 })] },
	{ name: "Lime aurora", main: [L(I.lime, ribbon(0.18, 70, 190, 1.1, 130), stip(1.4)), L(I.green, ribbon(0.24, 40, 160, 2.8, 70, 53), stip(1.4))], side: [L(I.lime, ribbon(0.7, 40, 70, 1.1, 80), stip(1.4)), L(I.green, ribbon(0.74, 20, 50, 2.8, 40, 53), stip(1.4))] },
]);

// ---------- J. Sunset horizons ----------
const sunset = fam("Sunset horizon", [
	{
		name: "Riso sunset",
		main: [L(I.sun, horizon(0.5, 1, 60), grain()), L(I.orange, horizon(0.7, 1.05, 80, 7), grain()), L(I.pink, horizon(0.86, 1.12, 90, 9), grain())],
		side: [L(I.sun, horizon(0.5, 1, 40), grain()), L(I.orange, horizon(0.7, 1.05, 40, 7), grain()), L(I.pink, horizon(0.86, 1.12, 40, 9), grain())],
	},
	{ name: "Dither sunset", main: [L(I.sun, horizon(0.45, 1, 0), bayer(8, 2)), L(I.red, horizon(0.75, 1.1, 0), bayer(8, 2))], side: [L(I.sun, horizon(0.5, 1), bayer(8, 2)), L(I.red, horizon(0.78, 1.1), bayer(8, 2))] },
	{ name: "Halftone sun on the line", main: [L(I.red, disc(0.92, 0.6, 84, 1, 0.5), dots(6, 45)), L(I.sun, horizon(0.6, 1, 0), lines(5, 0))], side: [L(I.red, disc(0.5, 0.74, 60, 1, 0.5), dots(5, 45)), L(I.sun, horizon(0.62, 1), lines(5, 0))] },
	{ name: "Dusk stipple", main: [L(I.purple, horizon(0.4, 1.0, 80), stip(), { k: 0.7 }), L(I.pink, horizon(0.62, 1.05, 90, 3), stip()), L(I.orange, horizon(0.82, 1.1, 90, 4), stip())], side: [L(I.purple, horizon(0.45, 1), stip(), { k: 0.7 }), L(I.pink, horizon(0.66, 1.05), stip()), L(I.orange, horizon(0.84, 1.1), stip())] },
	{ name: "Teal dawn", main: [L(I.aqua, horizon(0.45, 1, 80), grain()), L(I.mint, horizon(0.65, 1.05, 80, 4), grain()), L(I.sun, horizon(0.85, 1.1, 80, 6), grain())], side: [L(I.aqua, horizon(0.5, 1), grain()), L(I.mint, horizon(0.7, 1.05), grain()), L(I.sun, horizon(0.86, 1.1), grain())] },
	{ name: "Desert mezzotint", main: [L(I.ochre, horizon(0.4, 1, 120), mezz(2)), L(I.orange, horizon(0.7, 1.05, 140, 3), mezz(2)), L(I.burgundy, horizon(0.9, 1.15, 140, 5), mezz(2))], side: [L(I.ochre, horizon(0.5, 1), mezz(2)), L(I.orange, horizon(0.72, 1.05), mezz(2)), L(I.burgundy, horizon(0.9, 1.15), mezz(2))] },
	{ name: "Sunset rules", main: [L(I.orange, horizon(0.5, 1.05, 0), lines(7, 0)), L(I.red, disc(0.7, 0.66, 130, 1, 0.6), lines(4, 0))], side: [L(I.orange, horizon(0.55, 1.05), lines(7, 0)), L(I.red, disc(0.5, 0.7, 54, 1, 0.6), lines(4, 0))] },
	{ name: "Sky from the top", main: [L(I.blue, edge("top", 300, 80), grain(), { k: 0.7 }), L(I.pink, edge("top", 200, 120, 4), grain(), { dy: 60 }), L(I.sun, edge("top", 140, 120, 8), grain(), { dy: 120 })], side: [L(I.blue, edge("top", 300), grain(), { k: 0.7 }), L(I.pink, edge("top", 200), grain(), { dy: 60 })] },
	{ name: "Sidebar sunset", main: [L(I.orange, horizon(0.86, 1.05, 60), grain())], side: [L(I.sun, horizon(0.3, 0.8, 30), grain()), L(I.orange, horizon(0.55, 0.95, 30, 3), grain()), L(I.pink, horizon(0.72, 1.05, 30, 5), grain())] },
	{ name: "Night horizon", main: [L(I.fed, horizon(0.55, 1, 100), stip(1.3)), L(I.purple, horizon(0.75, 1.05, 100, 3), stip(1.3)), L(I.sun, disc(0.84, 0.66, 40, 1, 1), stip(1.3))], side: [L(I.fed, horizon(0.55, 1), stip(1.3)), L(I.purple, horizon(0.78, 1.05), stip(1.3))] },
]);

// ---------- K. Spray paint and airbrush ----------
const sprayed = fam("Spray paint", [
	{ name: "Ember spray", main: [L(I.ember, blob(1, 0, 600, 460, { wob: 0.7 }), spray())], side: [L(I.ember, sideGap(), spray())] },
	{ name: "Pink tag", main: [L(I.pink, band(0.72, 0.36, -28, 200, 160), spray(2.2))], side: [L(I.pink, band(0.5, 0.7, -28, 120, 60), spray(2.2))] },
	{ name: "Teal overspray", main: [L(I.teal, edge("right", 380, 220), spray(2))], side: [L(I.teal, edge("bottom", 420, 120), spray(2))] },
	{ name: "Green spray horizon", main: [L(I.green, horizon(0.55, 1.05, 140), spray())], side: [L(I.green, horizon(0.55, 1), spray())] },
	{ name: "Two cans", main: [L(I.pink, blob(1, 0, 520, 400, { wob: 0.7 }), spray()), L(I.sun, blob(0.82, 0.08, 460, 360, { wob: 0.7, seed: 4 }), spray())], side: [L(I.pink, sideGap(), spray()), L(I.sun, blob(0.6, 0.62, 160, 130), spray())] },
	{ name: "Blue mist", main: [L(I.blue, blob(0, 1, 640, 520, { wob: 0.6 }), spray(1.5), { k: 0.8 })], side: [L(I.blue, sideGap(), spray(1.5), { k: 0.8 })] },
	{ name: "Purple spray cloud", main: [L(I.purple, times(cloud(220, 0.4, 0.75), blob(0.8, 0.3, 760, 620)), spray())], side: [L(I.purple, times(cloud(160, 0.4, 0.7, 5), sideGap()), spray())] },
	{ name: "Sunflower drift", main: [L(I.sun, ribbon(0.2, 80, 220, 1, 150), spray(3))], side: [L(I.sun, ribbon(0.7, 40, 70, 1, 80), spray(3))] },
	{ name: "Red stencil", main: [L(I.red, max(disc(0.92, 0.3, 84, 1, 0.8), scaleBy(blob(0.92, 0.3, 190, 190), 0.5)), spray(2))], side: [L(I.red, max(disc(0.5, 0.68, 56, 1, 0.8), scaleBy(blob(0.5, 0.68, 120), 0.5)), spray(2))] },
	{ name: "Mint airbrush", main: [L(I.mint, blob(0.5, 1.1, 1000, 420, { wob: 0.4 }), spray(1.8)), L(I.lake, blob(0.5, 1.15, 700, 220), spray(1.8), { k: 0.7 })], side: [L(I.mint, horizon(0.5, 1), spray(1.8)), L(I.lake, horizon(0.8, 1.1), spray(1.8), { k: 0.7 })] },
]);

// ---------- L. Per surface: every page its own ink, screen and shape ----------
const VIEWS = ["chat", "list", "hosts", "network", "artifacts", "artifact", "schedules", "workflows", "transcripts", "github", "new", "config", "profile"];
const SCREENS: Screen[] = [dots(8, 15), stip(1.3), mezz(2), lines(6, 45), bayer(8, 2), grain(1), spray(2.4), dots(6, 60, "diamond"), lines(5, -30), speck(1.3)];
const PLACES: ((k: number) => Shape)[] = [
	() => blob(1, 0, 600, 460, { wob: 0.5 }),
	() => blob(0, 1, 620, 460, { wob: 0.5 }),
	() => blob(1, 1, 640, 480, { wob: 0.5 }),
	() => edge("top", 320, 140),
	() => edge("right", 380, 140),
	() => horizon(0.55, 1.05, 100),
	() => band(0.7, 0.3, -30, 360, 120),
	() => ribbon(0.2, 70, 200, 1, 120),
];
const perSurface = (name: string, inks: string[], v: number): Omit<Treatment, "family"> => {
	const pick = <T>(xs: T[], key: string, salt: number) => xs[Math.floor(hash(v * 97 + salt, key.length * 13 + key.charCodeAt(0) + key.charCodeAt(key.length - 1), 61) * xs.length)];
	const layer = (key: string): Layer => L(pick(inks, key, 1), pick(PLACES, key, 2)(0), pick(SCREENS, key, 3));
	const cache = new Map<string, Layer[]>();
	return {
		name,
		main: (view) => {
			const key = VIEWS.includes(view) ? view : "chat";
			if (!cache.has(key)) cache.set(key, [layer(key)]);
			return cache.get(key)!;
		},
		side: [L(pick(inks, "side", 4), sideGap(), pick(SCREENS, "side", 5))],
		card: [L(pick(inks, "card", 6), blob(1.04, -0.12, 120, 80), pick(SCREENS, "card", 7))],
	};
};
const mixed = fam("Per surface", [
	perSurface("Mixed warm", [I.ember, I.sun, I.pink, I.orange, I.coral], 1),
	perSurface("Mixed cool", [I.teal, I.fed, I.aqua, I.lake, I.mint], 2),
	perSurface("Mixed fluoro", [I.pink, I.yellow, I.aqua, I.orange, I.lime], 3),
	perSurface("Mixed earth", [I.ochre, I.oxblood, I.pine, I.hunter, I.burgundy], 4),
	perSurface("First pass inks", [I.ember, I.teal, I.ochre, I.pine, I.rose, I.oxblood], 5),
	perSurface("Mixed riso", [I.pink, I.teal, I.sun, I.fed, I.green, I.purple], 6),
	perSurface("Mixed blue and orange", [I.blue, I.orange, I.lake, I.ember], 7),
	perSurface("Mixed greens", [I.green, I.hunter, I.lime, I.mint, I.teal], 8),
	perSurface("Mixed berries", [I.burgundy, I.pink, I.purple, I.violet, I.coral], 9),
	perSurface("Mixed everything", Object.values(I).filter((c) => c !== I.press), 10),
]);

/** Every treatment, numbered from 1 in this order. */
export const TREATMENTS: Treatment[] = [...clay, ...stipple, ...mezzo, ...halftone, ...lined, ...dither, ...overprint, ...fibre, ...aurora, ...sunset, ...sprayed, ...mixed];
