import { test } from "node:test";
import assert from "node:assert/strict";
import { clampDockWidth, dragDockWidth, loadDockWidth, nudgeDockWidth, saveDockWidth, type KV } from "./dock-width.ts";

const mem = (init: Record<string, string> = {}): KV & { data: Record<string, string> } => {
	const data = { ...init };
	return { data, getItem: (k) => data[k] ?? null, setItem: (k, v) => void (data[k] = v) };
};

test("dragging the dock's left edge leftwards widens it, rightwards narrows it", () => {
	assert.equal(dragDockWidth(420, 800, 700, 1600), 520);
	assert.equal(dragDockWidth(420, 800, 900, 1600), 320);
});

test("the dock never gets narrower than a usable panel or wider than 60% of the window", () => {
	assert.equal(clampDockWidth(50, 1600), 300);
	assert.equal(clampDockWidth(5000, 1600), 960);
	assert.equal(clampDockWidth(5000, 1100), 660);
});

test("arrow keys nudge the width and stay inside the limits", () => {
	assert.equal(nudgeDockWidth(420, "ArrowLeft", 1600), 444);
	assert.equal(nudgeDockWidth(420, "ArrowRight", 1600), 396);
	assert.equal(nudgeDockWidth(300, "ArrowRight", 1600), 300);
});

test("a saved width comes back on this device, clamped to today's window", () => {
	const s = mem();
	saveDockWidth(s, 555);
	assert.equal(loadDockWidth(s, 1600), 555);
	assert.equal(loadDockWidth(s, 1100), 555);
	saveDockWidth(s, 900);
	assert.equal(loadDockWidth(s, 1100), 660);
});

test("nothing saved, or garbage saved, gives the default width", () => {
	assert.equal(loadDockWidth(mem(), 1600), 420);
	assert.equal(loadDockWidth(mem({ "dine.dock.width": "wide" }), 1600), 420);
});

test("storage that throws leaves the default and does not break", () => {
	const broken: KV = {
		getItem: () => {
			throw new Error("blocked");
		},
		setItem: () => {
			throw new Error("blocked");
		},
	};
	assert.equal(loadDockWidth(broken, 1600), 420);
	assert.doesNotThrow(() => saveDockWidth(broken, 500));
});
