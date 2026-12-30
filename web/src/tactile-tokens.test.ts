// Tactile's one colour, Ink blue (look.css): words on the blue, the blue's own words on every ground (the page, the
// cards and the tiles), words on its tint and the deep blue on that tint all hold AA (4.5:1), light and dark.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("./look.css", import.meta.url), "utf8");

/** The custom properties of the look.css block that starts with `start` (its selector and its first property). */
function block(start: string): Record<string, string> {
	const at = css.indexOf(start);
	assert.ok(at >= 0, `look.css has a block starting ${JSON.stringify(start)}`);
	const body = css.slice(css.indexOf("{", at) + 1, css.indexOf("}", at));
	return Object.fromEntries([...body.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}

const luminance = (hex: string) => {
	const v = hex.match(/^#([0-9a-f]{6})$/i);
	assert.ok(v, `${hex} is a #rrggbb colour`);
	const [r, g, b] = [0, 2, 4].map((i) => parseInt(v[1].slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
	const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
	return (x + 0.05) / (y + 0.05);
};

// The blue's tokens, then the page's grounds; dark overrides some of each.
const light = { ...block(":root:root {\n\t--blue:"), ...block(":root:root {\n\t--paper:") };
const dark = { ...light, ...block(':root:root[data-theme="dark"] {\n\t--blue-text:'), ...block(':root:root[data-theme="dark"] {\n\t--paper:') };

for (const [scheme, t] of [["light", light], ["dark", dark]] as const)
	test(`Ink blue, ${scheme}: words on it, its words on every ground and words on its tint hold AA`, () => {
		assert.equal(t["--blue"], "#1d3a6b");
		assert.ok(contrast(t["--blue-on"], t["--blue"]) >= 4.5, "words on the blue");
		for (const g of ["--paper", "--card", "--tile"]) assert.ok(contrast(t["--blue-text"], t[g]) >= 4.5, `the blue's words on ${g} ${t[g]}`);
		assert.ok(contrast(t["--blue-tint-ink"], t["--blue-tint"]) >= 4.5, "words on the tint");
		assert.ok(contrast(t["--blue-deep"], t["--blue-tint"]) >= 4.5, "the deep blue on the tint");
	});
