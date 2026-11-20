import { test } from "node:test";
import assert from "node:assert/strict";
import jsQR from "jsqr";
import { qr, qrSvgPath } from "./qr.ts";

/** The code as an RGBA image, 4 pixels a module, with its quiet zone. */
function image(text: string) {
	const m = qr(text);
	const scale = 4;
	const quiet = 4;
	const size = (m.length + quiet * 2) * scale;
	const px = new Uint8ClampedArray(size * size * 4).fill(255);
	for (let y = 0; y < m.length; y++)
		for (let x = 0; x < m.length; x++) {
			if (!m[y][x]) continue;
			for (let dy = 0; dy < scale; dy++)
				for (let dx = 0; dx < scale; dx++) {
					const o = (((y + quiet) * scale + dy) * size + (x + quiet) * scale + dx) * 4;
					px[o] = px[o + 1] = px[o + 2] = 0;
				}
		}
	return { px, size, modules: m.length };
}

for (const length of [1, 14, 40, 120, 160, 300, 900]) {
	test(`a scanner reads back ${length} characters`, () => {
		const text = Array.from({ length }, (_, i) => "dinery://pair#t=abc&m=0123-éZ"[i % 29]).join("");
		const { px, size } = image(text);
		const read = jsQR(px, size, size);
		assert.ok(read, "decoded");
		assert.equal(read.data, text);
	});
}

test("a device's sign-in link fits a small code", () => {
	const link = `dinery://pair#t=${"a".repeat(52)}&m=${"f".repeat(64)}`;
	// 33 modules a side or fewer: version 4 or less... at most version 8 (49).
	assert.ok(image(link).modules <= 49);
});

test("the drawing covers exactly the dark modules", () => {
	const m = qr("hello");
	const path = qrSvgPath(m);
	const dark = m.flat().filter(Boolean).length;
	assert.equal((path.match(/M/g) ?? []).length, dark);
});

test("text too long for any code is refused", () => {
	assert.throws(() => qr("x".repeat(3000)), /too long/);
});
