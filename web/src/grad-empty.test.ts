import { test } from "node:test";
import assert from "node:assert/strict";
import { EMPTIES, emptyFrom, type Anchor } from "./grad-empty.ts";

const at = (x: number, y: number, w = 320, h = 40, section: Anchor["section"] = "agents"): Anchor => ({ head: { x, y, w, h }, section });

/** Every layer's tone at a window point, its misregistration included. */
const tones = (layers: ReturnType<(typeof EMPTIES)[number]["print"]>["layers"], x: number, y: number) => layers.map((l) => l.shape(x - (l.dx ?? 0), y - (l.dy ?? 0), 1, 1));

test("the empty treatment comes from the address, then the saved one, else the first", () => {
	const max = EMPTIES.length;
	assert.equal(emptyFrom("?empty=3&place=7", "5", max), 3);
	assert.equal(emptyFrom("?place=7", "5", max), 5);
	assert.equal(emptyFrom(`?empty=${max + 1}`, null, max), 1);
	assert.equal(emptyFrom("?empty=0", "x", max), 1);
	assert.equal(emptyFrom("", null, max), 1);
});

test("about twenty treatments, each named once with a rule", () => {
	assert.ok(EMPTIES.length >= 20, `${EMPTIES.length}`);
	assert.equal(new Set(EMPTIES.map((e) => e.name)).size, EMPTIES.length);
	for (const e of EMPTIES) assert.ok(e.rule.length > 20, e.name);
});

test("no ink lands outside a treatment's frame", () => {
	const a = at(400, 300);
	for (const e of EMPTIES) {
		const { frame: f, layers } = e.print(a);
		assert.ok(f.w > 0 && f.h > 0, e.name);
		for (let i = 0; i <= 40; i++) {
			const x = f.x - 60 + ((f.w + 120) * i) / 40;
			for (const [px, py] of [
				[x, f.y - 2],
				[x, f.y + f.h + 2],
				[f.x - 2, f.y + (f.h * i) / 40],
				[f.x + f.w + 2, f.y + (f.h * i) / 40],
			])
				for (const t of tones(layers, px, py)) assert.equal(t, 0, `${e.name} at ${Math.round(px)},${Math.round(py)}`);
		}
	}
});

test("every treatment prints something round its message", () => {
	for (const e of EMPTIES) {
		const { frame: f, layers } = e.print(at(400, 300));
		let most = 0;
		for (let y = f.y; y < f.y + f.h; y += 4) for (let x = f.x; x < f.x + f.w; x += 4) most = Math.max(most, ...tones(layers, x, y));
		assert.ok(most > 0.3, `${e.name} peaks at ${most}`);
	}
});

test("the same composition in the same place relative to the message, wherever the message is", () => {
	const d = [237, -91];
	for (const e of EMPTIES) {
		const p = e.print(at(400, 300)), q = e.print(at(400 + d[0], 300 + d[1]));
		assert.deepEqual([q.frame.x - p.frame.x, q.frame.y - p.frame.y, q.frame.w, q.frame.h], [...d, p.frame.w, p.frame.h], e.name);
		for (let i = 0; i < 60; i++) {
			const x = p.frame.x + ((i * 37) % 97) / 97 * p.frame.w, y = p.frame.y + ((i * 53) % 89) / 89 * p.frame.h;
			const tp = tones(p.layers, x, y), tq = tones(q.layers, x + d[0], y + d[1]);
			tp.forEach((t, k) => assert.ok(Math.abs(t - tq[k]) < 1e-9, `${e.name} layer ${k} at ${Math.round(x)},${Math.round(y)}`));
		}
	}
});

test("only the section treatments change ink with the section", () => {
	for (const e of EMPTIES) {
		const inks = (s: Anchor["section"]) => e.print(at(400, 300, 320, 40, s)).layers.map((l) => l.ink).join();
		assert.equal(inks("agents") !== inks("runs"), e.bySection === true, e.name);
	}
});
