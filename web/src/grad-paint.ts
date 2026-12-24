// The printed fields' painter: tone maps (where an ink lands, 0 to 1) turned into ink by a print screen (grain,
// stipple, mezzotint, halftone dots, line screens, ordered dither, spray), each layer its own ink and a little off
// register, overprinted like a risograph. Pure and seeded: the same layers, size and seed give the same pixels.
// A contrast cap keeps every point of the field light (or, on dark paper, dark) enough for the page's text.

export type RGB = readonly [number, number, number];
/** Tone at a point, in CSS px of a surface w by h. */
export type Shape = (x: number, y: number, w: number, h: number) => number;

export type Screen =
	| { kind: "grain"; amt: number; px?: number }
	| { kind: "stipple"; px: number }
	| { kind: "mezz"; px: number }
	| { kind: "dots"; cell: number; angle: number; dot?: "round" | "diamond" | "ellipse" | "square" }
	| { kind: "lines"; period: number; angle: number; wave?: number }
	| { kind: "hatch"; period: number; angle: number }
	| { kind: "rings"; period: number; cx: number; cy: number }
	| { kind: "bayer"; n: 4 | 8; px: number }
	| { kind: "spray"; px: number }
	| { kind: "speckle"; px: number };

export type Layer = {
	ink: string;
	shape: Shape;
	screen: Screen;
	/** Strength, 0 to 1 (default 1). */
	k?: number;
	/** Misregistration, CSS px. */
	dx?: number;
	dy?: number;
	/** Unprinted specks where the drum missed, 0 to 1. */
	tooth?: number;
	/** Paper fibres printed in this ink: how many per 100 x 100 px. */
	fibres?: number;
};

export type PaintOpts = {
	seed: number;
	/** Device px per CSS px. */
	scale: number;
	dark: boolean;
	paper: RGB;
	text: RGB;
	/** The least contrast (WCAG) the text keeps over the field's mean colour. */
	target: number;
	/** CSS px rects where no text sits: the cap does not apply there. */
	free?: readonly { x: number; y: number; w: number; h: number }[];
	/** CSS px rects where text sits, each with its colour and least contrast: the cap applies near these only (`free`
	 * and `text` are not used for it). Away from every one the field prints at full strength. */
	busy?: readonly Busy[];
	/** Continuous tone only: no screen, tooth or fibres, because one even grain lies over the whole page instead. */
	flat?: boolean;
	/** Where this surface's top left sits in a larger picture, CSS px: screens, grain and tooth are keyed to the
	 * picture, so pieces of one field painted on different elements meet without a seam. */
	ox?: number;
	oy?: number;
};

export type Busy = { x: number; y: number; w: number; h: number; text: RGB; target: number };

// ---------- Noise ----------

export function hash(x: number, y: number, s: number): number {
	let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263) ^ Math.imul(s | 0, 1442695041);
	h = Math.imul(h ^ (h >>> 13), 1274126177);
	h ^= h >>> 16;
	return (h >>> 0) / 4294967296;
}

const fade = (t: number) => t * t * (3 - 2 * t);

export function vnoise(x: number, y: number, s: number): number {
	const ix = Math.floor(x), iy = Math.floor(y);
	const fx = fade(x - ix), fy = fade(y - iy);
	const a = hash(ix, iy, s), b = hash(ix + 1, iy, s), c = hash(ix, iy + 1, s), d = hash(ix + 1, iy + 1, s);
	return a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy;
}

export function fbm(x: number, y: number, s: number, oct = 3): number {
	let v = 0, a = 0.5, f = 1, n = 0;
	for (let i = 0; i < oct; i++) {
		v += a * vnoise(x * f, y * f, s + i * 17);
		n += a;
		a *= 0.5;
		f *= 2.03;
	}
	return v / n;
}

const clamp = (v: number) => (v < 0 ? 0 : v > 1 ? 1 : v);
export const smooth = (e0: number, e1: number, v: number) => fade(clamp((v - e0) / (e1 - e0)));

// ---------- Colour ----------

export function hex(c: string): RGB {
	const n = parseInt(c.replace("#", ""), 16);
	return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

const lin = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
export const luminance = (c: RGB) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
export function contrast(a: RGB, b: RGB): number {
	const la = luminance(a), lb = luminance(b);
	return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** The colour inks at these coverages print on paper: multiplied on light paper, laid over on dark. */
export function mix(paper: RGB, inks: readonly RGB[], cov: ArrayLike<number>, dark: boolean): [number, number, number] {
	const o: [number, number, number] = [paper[0], paper[1], paper[2]];
	for (let i = 0; i < inks.length; i++) {
		const c = cov[i], k = inks[i];
		if (c <= 0) continue;
		for (let j = 0; j < 3; j++) o[j] = dark ? o[j] * (1 - c) + k[j] * c : o[j] * (1 - c * (1 - k[j]));
	}
	return o;
}

// ---------- Screens ----------

const BAYER8 = (() => {
	const m = [0];
	let n = 1;
	while (n < 8) {
		const next: number[] = new Array(4 * n * n);
		for (let y = 0; y < n; y++)
			for (let x = 0; x < n; x++) {
				const v = 4 * m[y * n + x];
				next[y * 2 * n + x] = v;
				next[y * 2 * n + x + n] = v + 2;
				next[(y + n) * 2 * n + x] = v + 3;
				next[(y + n) * 2 * n + x + n] = v + 1;
			}
		m.splice(0, m.length, ...next);
		n *= 2;
	}
	return m;
})();
const BAYER4 = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/** The mezzotint's clumped noise: soft worms of value noise with a fine grit through them. */
const mezzNoise = (x: number, y: number, px: number, seed: number) =>
	0.62 * vnoise(x / (px * 1.6), y / (px * 0.9), seed) + 0.38 * hash(Math.floor((x / px) * 2), Math.floor((y / px) * 2), seed + 5);

/** Where a value of the mezzotint noise ranks among all its values (0 to 1), from a fixed sample of it. */
const MEZZ = (() => {
	const s: number[] = [];
	for (let i = 0; i < 4096; i++) s.push(mezzNoise((i % 64) * 3.7, Math.floor(i / 64) * 3.7, 2, 77));
	return Float64Array.from(s.sort((a, b) => a - b));
})();
function mezzRank(m: number) {
	let lo = 0, hi = MEZZ.length;
	while (lo < hi) {
		const mid = (lo + hi) >> 1;
		if (MEZZ[mid] < m) lo = mid + 1;
		else hi = mid;
	}
	return lo / MEZZ.length;
}

type Tone = (x: number, y: number) => number;

/** A rule of a line screen at tone t, `f` the point's place across its period (-0.5 to 0.5): a rule narrower than a
 * pixel inks that share of it. */
const thin = (t: number, f: number, period: number, aa: number) => clamp(((t * 0.5 - Math.abs(f)) * period) / aa + 0.5) * Math.min(1, (t * period) / aa);

/** Ink coverage (0 to 1) of a screen at CSS point (x, y), tone from `tone`, `aa` CSS px per device px. */
function cover(sc: Screen, x: number, y: number, ix: number, iy: number, tone: Tone, t: number, seed: number, aa: number): number {
	switch (sc.kind) {
		case "grain": {
			const p = sc.px ?? 0;
			const n = p ? hash(Math.floor(x / p), Math.floor(y / p), seed) : hash(ix, iy, seed);
			if (t <= 0) return 0;
			return clamp(t + (n - 0.5) * sc.amt * Math.min(1, t * 3));
		}
		case "stipple": {
			if (t <= 0) return 0;
			return hash(Math.floor(x / sc.px), Math.floor(y / sc.px), seed) < t ? 1 : 0;
		}
		case "mezz": {
			if (t <= 0) return 0;
			// Ranked against the noise's own spread, so a tone of t inks t of the paper.
			return mezzRank(mezzNoise(x, y, sc.px, seed)) < t ? 1 : 0;
		}
		case "dots": {
			const a = (sc.angle * Math.PI) / 180, ca = Math.cos(a), sa = Math.sin(a);
			const u = (x * ca + y * sa) / sc.cell, v = (-x * sa + y * ca) / sc.cell;
			const cu = Math.floor(u) + 0.5, cv = Math.floor(v) + 0.5;
			// Classic halftone: each cell takes the tone at its centre.
			const tc = tone((cu * ca - cv * sa) * sc.cell, (cu * sa + cv * ca) * sc.cell);
			if (tc <= 0.004) return 0;
			const fu = u - cu, fv = v - cv;
			let d: number, r: number;
			switch (sc.dot ?? "round") {
				case "diamond":
					d = Math.abs(fu) + Math.abs(fv);
					r = Math.sqrt(tc / 2);
					break;
				case "square":
					d = Math.max(Math.abs(fu), Math.abs(fv));
					r = Math.sqrt(tc) / 2;
					break;
				case "ellipse":
					d = Math.sqrt(fu * fu * 0.55 + fv * fv * 1.6);
					r = Math.sqrt(tc / Math.PI) * 0.95;
					break;
				default:
					d = Math.sqrt(fu * fu + fv * fv);
					r = Math.sqrt(tc / Math.PI);
			}
			// A dot narrower than a pixel inks that share of it.
			return clamp(((r - d) * sc.cell) / aa + 0.5) * Math.min(1, (2 * r * sc.cell) / aa);
		}
		case "lines": {
			const a = (sc.angle * Math.PI) / 180, ca = Math.cos(a), sa = Math.sin(a);
			const u = x * ca + y * sa;
			let v = -x * sa + y * ca;
			if (sc.wave) v += Math.sin(u / (sc.period * 6)) * sc.wave;
			const f = v / sc.period - Math.floor(v / sc.period) - 0.5;
			return thin(t, f, sc.period, aa);
		}
		case "hatch": {
			const one = (ang: number, tt: number) => {
				const a = (ang * Math.PI) / 180;
				const v = -x * Math.sin(a) + y * Math.cos(a);
				const f = v / sc.period - Math.floor(v / sc.period) - 0.5;
				return thin(tt, f, sc.period, aa);
			};
			return Math.max(one(sc.angle, Math.min(1, t * 1.5)), one(sc.angle + 90, clamp((t - 0.4) * 1.5)));
		}
		case "rings": {
			const dx = x - sc.cx, dy = y - sc.cy;
			const v = Math.sqrt(dx * dx + dy * dy);
			const f = v / sc.period - Math.floor(v / sc.period) - 0.5;
			return thin(t, f, sc.period, aa);
		}
		case "bayer": {
			const qx = Math.floor(x / sc.px), qy = Math.floor(y / sc.px);
			const tc = tone((qx + 0.5) * sc.px, (qy + 0.5) * sc.px);
			const n = sc.n, m = n === 8 ? BAYER8 : BAYER4;
			const thr = (m[(qy & (n - 1)) * n + (qx & (n - 1))] + 0.5) / (n * n);
			return tc > thr ? 1 : 0;
		}
		case "spray": {
			if (t <= 0) return 0;
			// Droplets of every size, thick where the can lingered, and a fine mist between them.
			const s = sc.px, gx = Math.floor(x / s), gy = Math.floor(y / s);
			for (let oy = -1; oy <= 1; oy++)
				for (let ox = -1; ox <= 1; ox++) {
					const cx = gx + ox, cy = gy + oy;
					const h = hash(cx, cy, seed + 11);
					const tc = tone((cx + 0.5) * s, (cy + 0.5) * s);
					// Droplets thin out fast where the tone is light: a stray one is a blot in the text.
					if (h > tc * tc * 1.3) continue;
					const r = s * (0.25 + 0.75 * hash(cx, cy, seed + 12) ** 2) * 0.9;
					const px = (cx + hash(cx, cy, seed + 13)) * s, py = (cy + hash(cx, cy, seed + 14)) * s;
					const d = Math.hypot(x - px, y - py);
					if (d < r) return 1;
				}
			return hash(ix, iy, seed + 15) < t * t * 0.55 ? 1 : 0;
		}
		case "speckle": {
			if (t <= 0) return 0;
			const s = sc.px * 4, gx = Math.floor(x / s), gy = Math.floor(y / s);
			if (hash(gx, gy, seed + 21) < t * 0.35) {
				const px = (gx + 0.5) * s + (hash(gx, gy, seed + 22) - 0.5) * s * 0.6, py = (gy + 0.5) * s + (hash(gx, gy, seed + 23) - 0.5) * s * 0.6;
				const r = sc.px * (0.4 + hash(gx, gy, seed + 24) * 0.9);
				if (Math.hypot(x - px, y - py) < r) return 1;
			}
			return hash(Math.floor(x / sc.px), Math.floor(y / sc.px), seed) < t * 0.75 ? 1 : 0;
		}
	}
}

// ---------- Painting ----------

const STEP = 4;
const FEATHER = 70;

/** Paints `layers` into an RGBA buffer of pw x ph device px. On light paper the result is opaque (white where no
 * ink) for a multiply blend; on dark paper it carries alpha for a normal blend. */
export function paint(buf: Uint8ClampedArray, pw: number, ph: number, layers: readonly Layer[], o: PaintOpts) {
	const w = pw / o.scale, h = ph / o.scale;
	const gw = Math.ceil(w / STEP) + 2, gh = Math.ceil(h / STEP) + 2;
	// On dark stock an ink prints a little dull and thin: it sinks into the paper instead of glowing on it.
	const inks = layers.map((l) => {
		const k = hex(l.ink);
		return (o.dark ? [0, 1, 2].map((j) => k[j] * 0.8 + o.paper[j] * 0.2) : k) as unknown as RGB;
	});
	const n = layers.length;
	// Tone on a coarse grid, then the cap.
	const grid = layers.map((l) => {
		const g = new Float32Array(gw * gh);
		const k = (l.k ?? 1) * (o.dark ? 0.8 : 1);
		for (let j = 0; j < gh; j++)
			for (let i = 0; i < gw; i++) g[j * gw + i] = clamp(l.shape(i * STEP - (l.dx ?? 0), j * STEP - (l.dy ?? 0), w, h) * k);
		return g;
	});
	const cov = new Float32Array(n);
	const free = o.free ?? [];
	// A screen prints whole dots of ink: where a dot is too dark (or, on dark paper, too light) for the text over it,
	// the eye sees noise in the letters whatever the mean, so such an ink keeps to a light tint where text can sit.
	// A random (frequency) screen is busier behind letters than a regular one, and both more than fine grain.
	const limFor = (text: RGB): number[] =>
		layers.map((l, i) => {
			const pc = contrast(text, mix(o.paper, [inks[i]], [1], o.dark));
			if (pc < 3) return 0.05;
			if (pc < 4.5) return 0.14;
			const k = l.screen.kind;
			return k === "grain" ? 0.7 : k === "dots" || k === "lines" || k === "hatch" || k === "rings" ? 0.5 : 0.18;
		});
	const lim = limFor(o.text);
	// With busy rects: the ones within reach of each row of the grid, and each one's own tint limits.
	const busy = o.busy;
	const rows = busy ? Array.from({ length: gh }, (_, j) => busy.filter((r) => j * STEP >= r.y - FEATHER && j * STEP <= r.y + r.h + FEATHER)) : [];
	const lims = new Map<Busy, number[]>();
	for (let p = 0; p < gw * gh; p++) {
		let any = false;
		for (let i = 0; i < n; i++) any ||= (cov[i] = grid[i][p]) > 0;
		if (!any) continue;
		const x = (p % gw) * STEP, y = Math.floor(p / gw) * STEP;
		let f = 0, text = o.text, target = o.target, lm = lim;
		if (busy) {
			// The nearest text sets the cap, which eases off over FEATHER px away from it.
			let d = Infinity, near: Busy | null = null;
			for (const r of rows[Math.floor(p / gw)]) {
				const e = Math.hypot(Math.max(r.x - x, 0, x - r.x - r.w), Math.max(r.y - y, 0, y - r.y - r.h));
				if (e < d || (e === d && near && r.target > near.target)) [d, near] = [e, r];
			}
			if (!near) continue;
			f = smooth(0, FEATHER, d);
			text = near.text;
			target = near.target;
			if (!lims.has(near)) lims.set(near, limFor(near.text));
			lm = lims.get(near)!;
		} else {
			// How far into free paper this point is: the cap eases off over FEATHER px inside a free rect, so a field
			// grows to full strength away from the text with no edge where the cap stops.
			for (const r of free) {
				const d = Math.min(r.x <= 0 ? Infinity : x - r.x, r.x + r.w >= w ? Infinity : r.x + r.w - x, r.y <= 0 ? Infinity : y - r.y, r.y + r.h >= h ? Infinity : r.y + r.h - y);
				if (x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h) f = Math.max(f, smooth(0, FEATHER, d));
			}
		}
		if (f >= 1) continue;
		const full = grid.map((g) => g[p]);
		for (let i = 0; i < n; i++) cov[i] = grid[i][p] = Math.min(grid[i][p], lm[i]);
		let lo = 1, hi = 1;
		if (contrast(text, mix(o.paper, inks, cov, o.dark)) < target) lo = 0;
		for (let it = 0; lo < hi && it < 9; it++) {
			const s = (lo + hi) / 2;
			for (let i = 0; i < n; i++) cov[i] = grid[i][p] * s;
			if (contrast(text, mix(o.paper, inks, cov, o.dark)) >= target) lo = s;
			else hi = s;
		}
		for (let i = 0; i < n; i++) grid[i][p] *= lo;
		if (f > 0) for (let i = 0; i < n; i++) grid[i][p] += (full[i] - grid[i][p]) * f;
	}
	const tones: Tone[] = grid.map((g) => (x: number, y: number) => {
		const fx = Math.max(0, Math.min(gw - 1.001, x / STEP)), fy = Math.max(0, Math.min(gh - 1.001, y / STEP));
		const i = Math.floor(fx), j = Math.floor(fy), u = fx - i, v = fy - j, q = j * gw + i;
		return g[q] * (1 - u) * (1 - v) + g[q + 1] * u * (1 - v) + g[q + gw] * (1 - u) * v + g[q + gw + 1] * u * v;
	});
	// Where each layer can print at all: its tone grid grown by the screen's cell, so empty paper is skipped.
	const reach = layers.map((l, i) => {
		const sc = l.screen;
		const cell = sc.kind === "dots" ? sc.cell : sc.kind === "bayer" ? sc.px : sc.kind === "spray" ? sc.px * 2 : sc.kind === "speckle" ? sc.px * 6 : 0;
		const r = Math.ceil(cell / STEP) + 1 + Math.ceil((Math.abs(l.dx ?? 0) + Math.abs(l.dy ?? 0)) / STEP);
		const g = grid[i], m = new Uint8Array(gw * gh);
		for (let j = 0; j < gh; j++)
			for (let k = 0; k < gw; k++) {
				if (g[j * gw + k] <= 0) continue;
				for (let b = Math.max(0, j - r); b <= Math.min(gh - 1, j + r); b++) m.fill(1, b * gw + Math.max(0, k - r), b * gw + Math.min(gw - 1, k + r) + 1);
			}
		return m;
	});
	const fib = layers.map((l, i) => (l.fibres ? fibres(pw, ph, o.scale, w, h, tones[i], l.fibres, o.seed + i * 101) : null));
	const aa = 1 / o.scale;
	const ox = o.ox ?? 0, oy = o.oy ?? 0, oix = Math.round(ox * o.scale), oiy = Math.round(oy * o.scale);
	const picture: Tone[] = tones.map((f) => (x, y) => f(x - ox, y - oy));
	const paperW: RGB = [1, 1, 1];
	for (let iy = 0; iy < ph; iy++) {
		const y = (iy + 0.5) / o.scale;
		for (let ix = 0; ix < pw; ix++) {
			const x = (ix + 0.5) / o.scale;
			let any = false;
			for (let i = 0; i < n; i++) {
				const l = layers[i];
				const lx = x - (l.dx ?? 0), ly = y - (l.dy ?? 0);
				const gi = Math.max(0, Math.min(gw - 1, Math.round(lx / STEP))), gj = Math.max(0, Math.min(gh - 1, Math.round(ly / STEP)));
				let c = 0;
				if (reach[i][gj * gw + gi]) {
					const t = tones[i](lx, ly);
					c = o.flat ? clamp(t) : cover(l.screen, lx + ox, ly + oy, ix + oix, iy + oiy, picture[i], t, o.seed + i * 31, aa);
				}
				if (o.flat) {
					cov[i] = c;
					any ||= c > 0;
					continue;
				}
				if (l.tooth && c > 0 && hash(ix + oix, iy + oiy, o.seed + i * 7 + 3) < l.tooth) c = 0;
				const f = fib[i];
				if (f && f[iy * pw + ix] > c) c = f[iy * pw + ix];
				cov[i] = c;
				any ||= c > 0;
			}
			const q = (iy * pw + ix) * 4;
			if (!any) {
				buf[q] = buf[q + 1] = buf[q + 2] = o.dark ? 0 : 255;
				buf[q + 3] = o.dark ? 0 : 255;
				continue;
			}
			if (!o.dark) {
				const m = mix(paperW, inks, cov, false);
				buf[q] = m[0] * 255;
				buf[q + 1] = m[1] * 255;
				buf[q + 2] = m[2] * 255;
				buf[q + 3] = 255;
			} else {
				// Laid over the dark paper: an overprint darkens where two inks meet.
				let r = 0, g = 0, b = 0, a = 0;
				for (let i = 0; i < n; i++) {
					const c = cov[i];
					if (c <= 0) continue;
					const k = inks[i];
					const kr = a > 0 ? k[0] * (1 - a) + r * k[0] * a * 1.15 : k[0];
					const kg = a > 0 ? k[1] * (1 - a) + g * k[1] * a * 1.15 : k[1];
					const kb = a > 0 ? k[2] * (1 - a) + b * k[2] * a * 1.15 : k[2];
					const na = a + c * (1 - a);
					r = (kr * c + r * a * (1 - c)) / na;
					g = (kg * c + g * a * (1 - c)) / na;
					b = (kb * c + b * a * (1 - c)) / na;
					a = na;
				}
				buf[q] = r * 255;
				buf[q + 1] = g * 255;
				buf[q + 2] = b * 255;
				buf[q + 3] = a * 255;
			}
		}
	}
}

/** Short curled fibres, printed where the layer has tone. */
function fibres(pw: number, ph: number, scale: number, w: number, h: number, tone: Tone, density: number, seed: number) {
	const out = new Float32Array(pw * ph);
	const count = Math.round((w * h * density) / 10000);
	for (let f = 0; f < count; f++) {
		const x0 = hash(f, 1, seed) * w, y0 = hash(f, 2, seed) * h;
		const t = tone(x0, y0);
		// Few or none where the tone is a faint tint (behind text), every one where the ink is solid.
		if (hash(f, 3, seed) > (t - 0.03) * 8) continue;
		const len = 8 + hash(f, 4, seed) * 20, a0 = hash(f, 5, seed) * Math.PI * 2, bend = (hash(f, 6, seed) - 0.5) * 2.4;
		const wid = (0.45 + hash(f, 7, seed) * 0.5) * scale;
		const steps = Math.ceil(len * scale * 2);
		for (let s = 0; s <= steps; s++) {
			const u = s / steps, a = a0 + bend * u;
			const px = (x0 + Math.cos(a) * len * u) * scale, py = (y0 + Math.sin(a) * len * u) * scale;
			const r = Math.ceil(wid);
			for (let yy = Math.floor(py - r); yy <= py + r; yy++)
				for (let xx = Math.floor(px - r); xx <= px + r; xx++) {
					if (xx < 0 || yy < 0 || xx >= pw || yy >= ph) continue;
					const d = Math.hypot(xx + 0.5 - px, yy + 0.5 - py);
					const c = clamp(wid - d + 0.5);
					if (c > out[yy * pw + xx]) out[yy * pw + xx] = c;
				}
		}
	}
	return out;
}

// ---------- Shapes ----------

/** A soft blob at (cx, cy) as fractions of the surface, radii in px, its edge bitten by noise. */
export const blob =
	(cx: number, cy: number, rx: number, ry = rx, opts: { rot?: number; wob?: number; seed?: number; core?: number } = {}): Shape =>
	(x, y, w, h) => {
		const a = ((opts.rot ?? 0) * Math.PI) / 180;
		let dx = x - cx * w, dy = y - cy * h;
		[dx, dy] = [dx * Math.cos(a) + dy * Math.sin(a), -dx * Math.sin(a) + dy * Math.cos(a)];
		let d = Math.sqrt((dx / rx) ** 2 + (dy / ry) ** 2);
		if (opts.wob) d += (fbm(x / 140, y / 140, opts.seed ?? 3) - 0.5) * opts.wob;
		const core = opts.core ?? 0;
		return 1 - smooth(core, 1, d);
	};

/** A hard disc (a printed sun), tone falling across it from top to bottom. */
export const disc =
	(cx: number, cy: number, r: number, top = 1, bottom = 0.35): Shape =>
	(x, y, w, h) => {
		const dx = x - cx * w, dy = y - cy * h;
		const d = Math.sqrt(dx * dx + dy * dy);
		if (d > r + 0.5) return 0;
		const v = (dy + r) / (2 * r);
		return (top + (bottom - top) * v) * clamp(r + 0.5 - d);
	};

/** Fading in from an edge, `depth` px deep, its front ragged. */
export const edge =
	(side: "top" | "bottom" | "left" | "right", depth: number, wob = 0, seed = 7): Shape =>
	(x, y, w, h) => {
		const d = side === "top" ? y : side === "bottom" ? h - y : side === "left" ? x : w - x;
		const along = side === "top" || side === "bottom" ? x : y;
		const r = wob ? (fbm(along / 180, 0.5, seed) - 0.5) * wob : 0;
		return 1 - smooth(0, depth, d + r);
	};

/** A horizon: tone rising toward the bottom between `from` and `to` (fractions of the height), the line wavy. */
export const horizon =
	(from: number, to: number, wave = 0, seed = 5): Shape =>
	(x, y, w, h) => {
		const off = wave ? (fbm(x / 260, 1.5, seed) - 0.5) * wave : 0;
		return smooth(from * h, to * h, y + off);
	};

/** A band across the surface at `angle` degrees through (cx, cy), `width` px, soft both sides. */
export const band =
	(cx: number, cy: number, angle: number, width: number, wob = 0, seed = 9): Shape =>
	(x, y, w, h) => {
		const a = (angle * Math.PI) / 180;
		const along = (x - cx * w) * Math.cos(a) + (y - cy * h) * Math.sin(a);
		let d = -(x - cx * w) * Math.sin(a) + (y - cy * h) * Math.cos(a);
		if (wob) d += (fbm(along / 220, 2.5, seed) - 0.5) * wob;
		return 1 - smooth(0, width / 2, Math.abs(d));
	};

/** An aurora ribbon: a sine wave across the surface with noise in it. */
export const ribbon =
	(cy: number, amp: number, len: number, phase: number, width: number, seed = 13): Shape =>
	(x, y, w, h) => {
		const c = cy * h + Math.sin(x / len + phase) * amp + (fbm(x / 200, 0.3, seed) - 0.5) * amp * 1.4;
		const d = (y - c) / width;
		// Curtains: brighter along the bottom edge, trailing up.
		const shp = d > 0 ? Math.exp(-d * d * 6) : Math.exp(-d * d * 0.9);
		const rays = 0.65 + 0.35 * fbm(x / 26, 0.7, seed + 1, 2);
		return shp * rays;
	};

/** A cloud: noise thresholded softly. */
export const cloud =
	(size: number, lo: number, hi: number, seed = 21): Shape =>
	(x, y) =>
		smooth(lo, hi, fbm(x / size, y / size, seed, 4));

/** A straight ramp at `angle` degrees (0 is left to right), from fraction a to b of the diagonal. */
export const ramp =
	(angle: number, a: number, b: number): Shape =>
	(x, y, w, h) => {
		const r = (angle * Math.PI) / 180, ca = Math.cos(r), sa = Math.sin(r);
		const span = Math.abs(w * ca) + Math.abs(h * sa);
		const p = ((x - w / 2) * ca + (y - h / 2) * sa) / span + 0.5;
		return smooth(a, b, p);
	};

/** Tone held constant. */
export const flat =
	(t: number): Shape =>
	() =>
		t;

export const max =
	(...s: Shape[]): Shape =>
	(x, y, w, h) => {
		let m = 0;
		for (const f of s) m = Math.max(m, f(x, y, w, h));
		return m;
	};

export const times =
	(a: Shape, b: Shape): Shape =>
	(x, y, w, h) =>
		a(x, y, w, h) * b(x, y, w, h);

export const scaleBy =
	(a: Shape, k: number): Shape =>
	(x, y, w, h) =>
		a(x, y, w, h) * k;

/** Quantised to `n` flat steps (a stepped sunset). */
export const steps =
	(a: Shape, n: number): Shape =>
	(x, y, w, h) =>
		Math.floor(a(x, y, w, h) * n + 0.001) / n;

/** A hard-edged slab through (cx, cy) at `angle` degrees, `width` px across, tone running from `a` to `b` along it. */
export const slab =
	(cx: number, cy: number, angle: number, width: number, a = 1, b = 0.4): Shape =>
	(x, y, w, h) => {
		const r = (angle * Math.PI) / 180;
		const dx = x - cx * w, dy = y - cy * h;
		const across = -dx * Math.sin(r) + dy * Math.cos(r);
		const along = dx * Math.cos(r) + dy * Math.sin(r);
		const inside = clamp(width / 2 + 0.5 - Math.abs(across));
		const span = Math.hypot(w, h) / 2;
		return inside * (a + (b - a) * clamp(along / span + 0.5));
	};

/** Tone everywhere but the middle: the edges of the sheet inked. */
export const vignette =
	(rx: number, ry: number, soft = 0.6): Shape =>
	(x, y, w, h) => {
		const d = Math.sqrt(((x - w / 2) / (w * rx)) ** 2 + ((y - h / 2) / (h * ry)) ** 2);
		return smooth(1 - soft, 1, d);
	};
