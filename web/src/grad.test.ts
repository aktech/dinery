import { test } from "node:test";
import assert from "node:assert/strict";
import { contrast, hex, paint, blob, flat, type Layer, type RGB } from "./grad-paint.ts";
import { TREATMENTS } from "./grad-specs.ts";
import { gradFrom } from "./grad-pick.ts";

const paper: RGB = hex("#f8f3e9");
const text: RGB = hex("#2a241b");
const opts = { seed: 7, scale: 1, dark: false, paper, text, target: 6.5 };

test("at least a hundred treatments, each with its own name", () => {
	assert.ok(TREATMENTS.length >= 100, `${TREATMENTS.length}`);
	assert.equal(new Set(TREATMENTS.map((t) => t.name)).size, TREATMENTS.length);
});

test("a field paints the same pixels every time", () => {
	const layers: Layer[] = [{ ink: "#00838a", shape: blob(1, 0, 60, 50), screen: { kind: "mezz", px: 2 } }];
	const a = new Uint8ClampedArray(80 * 60 * 4), b = new Uint8ClampedArray(80 * 60 * 4);
	paint(a, 80, 60, layers, opts);
	paint(b, 80, 60, layers, opts);
	assert.deepEqual(a, b);
	assert.ok(a.some((v, i) => i % 4 !== 3 && v < 250), "some ink printed");
});

test("a dark ink is held to a tint light enough for the text over it", () => {
	const layers: Layer[] = [{ ink: "#3d5588", shape: flat(1), screen: { kind: "stipple", px: 1 } }];
	const w = 64, h = 64, buf = new Uint8ClampedArray(w * h * 4);
	paint(buf, w, h, layers, opts);
	// The mean colour (what the eye sees of a fine screen) multiplied onto the paper.
	const mean = [0, 1, 2].map((c) => {
		let s = 0;
		for (let i = 0; i < w * h; i++) s += buf[i * 4 + c] / 255;
		return (s / (w * h)) * paper[c];
	}) as unknown as RGB;
	assert.ok(contrast(text, mean) >= 6, `${contrast(text, mean)}`);
	assert.ok(contrast(text, mean) < contrast(text, paper) - 0.3, "still printed, not left blank");
});

test("the treatment comes from the address, then the saved one, else the ember to teal wash", () => {
	assert.equal(gradFrom("?demo=agents&grad=37", null, 120), 37);
	assert.equal(gradFrom("?demo=agents", "12", 120), 12);
	assert.equal(gradFrom("?grad=999", "12", 120), 12);
	assert.equal(gradFrom("?grad=x", null, 120), 101);
	assert.equal(gradFrom("?grad=0", null, 120), 0);
});


test("away from text (a free rect) the same ink prints at full strength", () => {
	const layers: Layer[] = [{ ink: "#3d5588", shape: flat(1), screen: { kind: "stipple", px: 1 } }];
	const w = 32, h = 32, buf = new Uint8ClampedArray(w * h * 4);
	paint(buf, w, h, layers, { ...opts, free: [{ x: -8, y: -8, w: 64, h: 64 }] });
	const inked = Array.from({ length: w * h }, (_, i) => buf[i * 4] < 200).filter(Boolean).length;
	assert.ok(inked > w * h * 0.95, `${inked}`);
});

test("each screen inks about as much paper as its tone asks", () => {
	const w = 160, h = 160;
	for (const tone of [0.15, 0.5])
		for (const screen of [{ kind: "mezz", px: 2 }, { kind: "stipple", px: 1.2 }, { kind: "dots", cell: 8, angle: 15 }, { kind: "bayer", n: 8, px: 2 }] as const) {
			const buf = new Uint8ClampedArray(w * h * 4);
			paint(buf, w, h, [{ ink: "#ff48b0", shape: flat(tone), screen }], { ...opts, free: [{ x: -8, y: -8, w: 200, h: 200 }] });
			// Fluoro pink's green channel is 72: the share of the way from paper white to it is the coverage.
			const cov = Array.from({ length: w * h }, (_, i) => (255 - buf[i * 4 + 1]) / (255 - 72)).reduce((a, b) => a + b, 0) / (w * h);
			assert.ok(Math.abs(cov - tone) < 0.04, `${screen.kind} at ${tone}: ${cov.toFixed(3)}`);
		}
});

test("with busy rects the cap holds behind the text and lifts away from it", () => {
	const layers: Layer[] = [{ ink: "#3d5588", shape: flat(1), screen: { kind: "stipple", px: 1 } }];
	const w = 240, h = 40, buf = new Uint8ClampedArray(w * h * 4);
	paint(buf, w, h, layers, { ...opts, target: 4.5, busy: [{ x: 0, y: 0, w: 40, h: 40, text, target: 6 }] });
	const mean = (x0: number, x1: number) =>
		[0, 1, 2].map((c) => {
			let s = 0;
			for (let y = 0; y < h; y++) for (let x = x0; x < x1; x++) s += (buf[(y * w + x) * 4 + c] / 255) * paper[c];
			return s / ((x1 - x0) * h);
		}) as unknown as RGB;
	assert.ok(contrast(text, mean(0, 40)) >= 6, `behind the text ${contrast(text, mean(0, 40))}`);
	const far = Array.from({ length: h }, (_, y) => Array.from({ length: 40 }, (_, x) => buf[(y * w + 200 + x) * 4] < 200)).flat().filter(Boolean).length;
	assert.ok(far > 40 * h * 0.95, `away from it ${far}`);
});

test("a field painted in two pieces, each told where it sits, matches the field painted whole", () => {
	// Screens and grain keyed to the whole picture, so a field split across a card and the page shows no seam.
	for (const screen of [{ kind: "dots", cell: 6, angle: 45 }, { kind: "lines", period: 5, angle: 30 }, { kind: "stipple", px: 1.2 }, { kind: "bayer", n: 8, px: 2 }, { kind: "spray", px: 2.4 }] as const) {
		const shape = (x: number, y: number) => (x + y) / 200;
		const w = 80, h = 40, full = new Uint8ClampedArray(w * h * 4), right = new Uint8ClampedArray(30 * h * 4);
		const o = { ...opts, free: [{ x: -500, y: -500, w: 2000, h: 2000 }] };
		paint(full, w, h, [{ ink: "#ff6b3d", shape, screen, tooth: 0.05 }], o);
		paint(right, 30, h, [{ ink: "#ff6b3d", shape: (x, y) => shape(x + 50, y), screen, tooth: 0.05 }], { ...o, ox: 50, oy: 0 });
		for (let y = 0; y < h; y++)
			for (let x = 0; x < 30; x++) assert.equal(right[(y * 30 + x) * 4 + 1], full[(y * w + x + 50) * 4 + 1], `${screen.kind} at ${x},${y}`);
	}
});

test("a faint tone prints a faint screen: line, hatch, ring and dot screens too", () => {
	// A line or dot thinner than a pixel covers that share of it, not half of it.
	const w = 120, h = 120;
	for (const screen of [{ kind: "lines", period: 5, angle: 0 }, { kind: "lines", period: 4, angle: 45 }, { kind: "hatch", period: 6, angle: 45 }, { kind: "rings", period: 7, cx: 0, cy: 0 }, { kind: "dots", cell: 6, angle: 45 }] as const)
		for (const tone of [0.02, 0.1]) {
			const buf = new Uint8ClampedArray(w * h * 4);
			paint(buf, w, h, [{ ink: "#ff48b0", shape: flat(tone), screen }], { ...opts, free: [{ x: -8, y: -8, w: 200, h: 200 }] });
			const cov = Array.from({ length: w * h }, (_, i) => (255 - buf[i * 4 + 1]) / (255 - 72)).reduce((a, b) => a + b, 0) / (w * h);
			assert.ok(cov < tone * 1.6 + 0.01, `${screen.kind} ${screen.period ?? screen.cell} at ${tone}: ${cov.toFixed(3)}`);
		}
});
