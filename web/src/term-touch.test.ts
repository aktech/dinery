import { test } from "node:test";
import assert from "node:assert/strict";
import { linkAtCell, linksOnRow, oscLinkAt, span, touchPress, wordAtCell, type LineSource } from "./term-touch.ts";

/** A screen of `cols` columns; a row ending in "\" continues on the next one (wraps). Wide characters take 2 cells. */
function screen(rows: string[], cols = 20): LineSource {
	return {
		line(y) {
			if (y < 0 || y >= rows.length) return undefined;
			const cells: { chars: string; width: number }[] = [];
			for (const ch of rows[y]) {
				const wide = /\p{Script=Han}/u.test(ch);
				cells.push({ chars: ch, width: wide ? 2 : 1 });
				if (wide) cells.push({ chars: "", width: 0 });
			}
			while (cells.length < cols) cells.push({ chars: "", width: 1 });
			return { wrapped: y > 0 && rows[y - 1].length === cols, cells };
		},
	};
}

test("a tap on a link's cell finds its address", () => {
	const s = screen(["$ open https://a.example/pr/1 ok"], 40);
	assert.equal(linkAtCell(s, { x: 7, y: 0 })?.url, "https://a.example/pr/1");
	assert.equal(linkAtCell(s, { x: 2, y: 0 }), null);
});

test("a link wrapped onto the next row is found whole from either row", () => {
	const s = screen(["see https://a.example", "/pull/12 done"], 21);
	assert.equal(linkAtCell(s, { x: 2, y: 1 })?.url, "https://a.example/pull/12");
	assert.deepEqual(linkAtCell(s, { x: 5, y: 0 }), { url: "https://a.example/pull/12", start: { x: 4, y: 0 }, end: { x: 7, y: 1 } });
});

test("wide characters before a link do not shift where it is", () => {
	const s = screen(["漢字 https://a.example/x"], 30);
	// 漢字 take cells 0-3, the space cell 4, the link starts at cell 5.
	assert.equal(linkAtCell(s, { x: 5, y: 0 })?.url, "https://a.example/x");
	assert.equal(linkAtCell(s, { x: 4, y: 0 }), null);
});

test("a long press selects the word under it, ending at its last cell", () => {
	const s = screen(["error: cannot find module foo"], 40);
	assert.deepEqual(wordAtCell(s, { x: 9, y: 0 }), { start: { x: 7, y: 0 }, end: { x: 12, y: 0 } });
	assert.deepEqual(wordAtCell(s, { x: 0, y: 0 }), { start: { x: 0, y: 0 }, end: { x: 5, y: 0 } });
});

test("a long press on a link selects the whole address", () => {
	const s = screen(["at https://a.example/a(b), see"], 40);
	assert.deepEqual(wordAtCell(s, { x: 10, y: 0 }), { start: { x: 3, y: 0 }, end: { x: 24, y: 0 } });
});

test("a long press on blank space selects nothing", () => {
	assert.equal(wordAtCell(screen(["ab   cd"]), { x: 3, y: 0 }), null);
	assert.equal(wordAtCell(screen(["ab"]), { x: 15, y: 0 }), null);
});

test("a selection between two cells, either way round, as xterm's select() takes it", () => {
	assert.deepEqual(span({ x: 2, y: 5 }, { x: 4, y: 5 }, 80), { col: 2, row: 5, length: 3 });
	assert.deepEqual(span({ x: 4, y: 6 }, { x: 78, y: 5 }, 80), { col: 78, row: 5, length: 7 });
});

test("an OSC 8 link covers the cells from where it opened to where it closed", () => {
	const links = [{ url: "https://a.example/", start: { x: 5, y: 10 }, end: { x: 3, y: 11 } }];
	assert.equal(oscLinkAt(links, { x: 5, y: 10 }), "https://a.example/");
	assert.equal(oscLinkAt(links, { x: 70, y: 10 }), "https://a.example/");
	assert.equal(oscLinkAt(links, { x: 2, y: 11 }), "https://a.example/");
	assert.equal(oscLinkAt(links, { x: 3, y: 11 }), null);
	assert.equal(oscLinkAt(links, { x: 4, y: 10 }), null);
});

test("an OSC 8 link written later over the same cells wins", () => {
	const links = [
		{ url: "https://old.example/", start: { x: 0, y: 1 }, end: { x: 9, y: 1 } },
		{ url: "https://new.example/", start: { x: 0, y: 1 }, end: { x: 9, y: 1 } },
	];
	assert.equal(oscLinkAt(links, { x: 2, y: 1 }), "https://new.example/");
});

test("a touch that lifts quickly where it landed is a tap", () => {
	const p = touchPress();
	p.start(100, 100, 0);
	p.move(103, 102);
	assert.equal(p.end(200), "tap");
});

test("a touch held still is a long press, once it has been held long enough", () => {
	const p = touchPress();
	p.start(100, 100, 0);
	assert.equal(p.held(200), false);
	assert.equal(p.held(500), true);
	assert.equal(p.end(900), "hold");
});

test("a touch that travels is a swipe, and never becomes a long press or a tap", () => {
	const p = touchPress();
	p.start(100, 100, 0);
	assert.equal(p.move(100, 130), true);
	assert.equal(p.held(800), false);
	assert.equal(p.end(900), "swipe");
});

test("the links that touch a row, for the mouse's link underline: a wrapped one from either of its rows", () => {
	const s = screen(["a https://x.example", "https://y.example/abc", "/def end"], 21);
	assert.deepEqual(
		linksOnRow(s, 0).map((l) => l.url),
		["https://x.example"],
	);
	assert.deepEqual(
		linksOnRow(s, 2).map((l) => [l.url, l.start, l.end]),
		[["https://y.example/abc/def", { x: 0, y: 1 }, { x: 3, y: 2 }]],
	);
});
