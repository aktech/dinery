import { test } from "node:test";
import assert from "node:assert/strict";
import { pinchZoom, touchScroller, type ScrollView } from "./touch-scroll.ts";

/** A terminal with 20 px rows that records where each scroll went. */
function view(buffer: "normal" | "alternate", mouse = "none") {
	const log: string[] = [];
	const v: ScrollView = {
		rowHeight: () => 20,
		buffer: () => buffer,
		mouse: () => mouse,
		scrollLines: (n) => log.push(`history ${n}`),
		wheel: (n, x, y) => log.push(`wheel ${n} at ${x},${y}`),
	};
	return { v, log };
}

test("dragging a finger down a plain agent's terminal scrolls its history back, a line per row of travel", () => {
	const { v, log } = view("normal");
	const s = touchScroller(v);
	s.start(100);
	s.move(5, 170);
	s.move(5, 180);
	assert.deepEqual(log, ["history -3", "history -1"]);
});

test("dragging a finger up scrolls toward the newest output", () => {
	const { v, log } = view("normal");
	const s = touchScroller(v);
	s.start(100);
	s.move(5, 59);
	assert.deepEqual(log, ["history 2"]);
});

test("a full-screen agent gets the swipe as wheel steps where the finger is, mouse reporting on or not", () => {
	for (const [buffer, mouse] of [["alternate", "any"], ["alternate", "none"], ["normal", "vt200"]] as const) {
		const { v, log } = view(buffer, mouse);
		const s = touchScroller(v);
		s.start(100);
		s.move(32, 145);
		assert.deepEqual(log, ["wheel -2 at 32,145"], `${buffer} ${mouse}`);
	}
});

test("a new touch starts from where it lands, not from the last one's leftover travel", () => {
	const { v, log } = view("normal");
	const s = touchScroller(v);
	s.start(100);
	s.move(5, 115);
	s.end();
	s.start(300);
	s.move(5, 310);
	assert.deepEqual(log, []);
});

/** A terminal whose text size a pinch sets, recording each size it was given. */
function sized(size: number) {
	const sizes: number[] = [];
	return { sizes, view: { size: () => size, setSize: (n: number) => void (sizes.push(n), (size = n)) } };
}

test("spreading two fingers makes the text larger in proportion, a whole pixel at a time", () => {
	const { sizes, view } = sized(12);
	const p = pinchZoom(view);
	p.start(100);
	p.move(110);
	p.move(125);
	p.move(150);
	assert.deepEqual(sizes, [13, 15, 18]);
});

test("pinching in makes it smaller, never under the smallest size, and a move within the same pixel sets nothing", () => {
	const { sizes, view } = sized(12);
	const p = pinchZoom(view);
	p.start(200);
	p.move(198);
	p.move(150);
	p.move(20);
	// 198/200 of 12 px is still 12; 150/200 is 9, under the smallest (10); further in stays at 10.
	assert.deepEqual(sizes, [10]);
});

test("fingers moving with no pinch started set nothing", () => {
	const { sizes, view } = sized(12);
	const p = pinchZoom(view);
	p.move(300);
	p.start(100);
	p.end();
	p.move(300);
	assert.deepEqual(sizes, []);
});
