import { test } from "node:test";
import assert from "node:assert/strict";
import { contrast, hex, paint, blob, flat, type Layer, type RGB } from "./grad-paint.ts";
import { TREATMENTS } from "./grad-specs.ts";
import { gradFrom, stepGrad } from "./grad-pick.ts";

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

test("the treatment comes from the address, then the saved one", () => {
	assert.equal(gradFrom("?demo=agents&grad=37", null, 120), 37);
	assert.equal(gradFrom("?demo=agents", "12", 120), 12);
	assert.equal(gradFrom("?grad=999", "12", 120), 12);
	assert.equal(gradFrom("?grad=x", null, 120), 1);
	assert.equal(gradFrom("?grad=0", null, 120), 0);
});

test("stepping wraps round the ends", () => {
	assert.equal(stepGrad(1, -1, 120), 120);
	assert.equal(stepGrad(120, 1, 120), 1);
	assert.equal(stepGrad(36, 1, 120), 37);
});

test("away from text (a free rect) the same ink prints at full strength", () => {
	const layers: Layer[] = [{ ink: "#3d5588", shape: flat(1), screen: { kind: "stipple", px: 1 } }];
	const w = 32, h = 32, buf = new Uint8ClampedArray(w * h * 4);
	paint(buf, w, h, layers, { ...opts, free: [{ x: -8, y: -8, w: 64, h: 64 }] });
	const inked = Array.from({ length: w * h }, (_, i) => buf[i * 4] < 200).filter(Boolean).length;
	assert.ok(inked > w * h * 0.95, `${inked}`);
});
