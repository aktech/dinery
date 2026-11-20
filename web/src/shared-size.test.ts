import { test } from "node:test";
import assert from "node:assert/strict";
import { claiming, SharedSize, type Grid } from "./shared-size.ts";

/** A viewer whose own box fits `own`: what its grid was set to and what it asked the session for. */
function viewer(own: Grid) {
	const v = { own, grid: null as Grid | null, sent: [] as Grid[] };
	const size = new SharedSize({ own: () => v.own, grid: (g) => void (v.grid = g), send: (g) => void v.sent.push(g) });
	return { v, size };
}

test("a session that tells its size sets the grid, whatever this viewer's box", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 40, rows: 30 });
	assert.deepEqual(v.grid, { cols: 40, rows: 30 });
});

test("a viewer that acts while another viewer's size holds takes the terminal back, once", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 175, rows: 52 });
	size.heard({ cols: 40, rows: 30 });
	size.claim();
	size.claim();
	assert.deepEqual(v.sent, [{ cols: 175, rows: 52 }]);
	// The grid changes when the session says so, in line with its output, not before.
	assert.deepEqual(v.grid, { cols: 40, rows: 30 });
	size.heard({ cols: 175, rows: 52 });
	assert.deepEqual(v.grid, { cols: 175, rows: 52 });
});

test("a viewer whose size the terminal has sends nothing when it acts", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 175, rows: 52 });
	size.claim();
	assert.deepEqual(v.sent, []);
});

test("a layout change (a strip above the terminal, a resize while the stream was down) is sent on the open stream", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 175, rows: 52 });
	v.own = { cols: 175, rows: 49 };
	size.claim();
	assert.deepEqual(v.sent, [{ cols: 175, rows: 49 }]);
});

test("asked again after the session answered another viewer, it asks again", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 40, rows: 30 });
	size.claim();
	size.heard({ cols: 175, rows: 52 });
	size.heard({ cols: 40, rows: 30 });
	size.claim();
	assert.deepEqual(v.sent, [{ cols: 175, rows: 52 }, { cols: 175, rows: 52 }]);
});

test("with a session that never tells a size, the grid follows this viewer's box as before", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.claim();
	assert.deepEqual(v.grid, { cols: 175, rows: 52 });
	assert.deepEqual(v.sent, [{ cols: 175, rows: 52 }]);
	size.claim();
	assert.equal(v.sent.length, 1, "nothing new to send");
	v.own = { cols: 120, rows: 40 };
	size.claim();
	assert.deepEqual(v.grid, { cols: 120, rows: 40 });
	assert.deepEqual(v.sent.at(-1), { cols: 120, rows: 40 });
});

test("a new stream forgets the old one's size until its session tells one", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.heard({ cols: 40, rows: 30 });
	size.opened();
	size.claim();
	assert.deepEqual(v.grid, { cols: 175, rows: 52 });
});

test("a box with no size yet (not laid out) changes nothing", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	const none = new SharedSize({ own: () => undefined, grid: (g) => void (v.grid = g), send: (g) => void v.sent.push(g) });
	none.opened();
	none.claim();
	assert.equal(v.grid, null);
	assert.deepEqual(v.sent, []);
	void size;
});

test("a size this viewer took while its stream was down is sent when the next stream opens", () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	size.opened();
	size.claim();
	v.sent.length = 0;
	// The box changes while the stream is reconnecting; the attach already carried the old size.
	v.own = { cols: 150, rows: 52 };
	size.claim();
	size.opened();
	v.sent.length = 0;
	size.claim();
	assert.deepEqual(v.sent, [{ cols: 150, rows: 52 }], "sent on the new stream");
});

test("a viewer that types takes the terminal first, so the program reads the keys at its size", async () => {
	const { v, size } = viewer({ cols: 175, rows: 52 });
	const order: string[] = [];
	const t = {
		next: async () => undefined,
		write: async () => void order.push("write"),
		resize: async (cols: number, rows: number) => void order.push(`resize ${cols}x${rows}`),
		close: async () => {},
	};
	const typed = claiming(t, size);
	size.opened();
	size.heard({ cols: 40, rows: 30 });
	v.sent.length = 0;
	await typed.write(new Uint8Array([104]));
	assert.deepEqual(v.sent, [{ cols: 175, rows: 52 }]);
	assert.deepEqual(order, ["write"]);
	await typed.resize(1, 2);
	assert.deepEqual(order, ["write", "resize 1x2"]);
});
