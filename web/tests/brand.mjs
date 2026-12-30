// Writes dinery's brand SVGs into web/public/brand/ and renders the PNGs from
// them (scripts/brand-pngs.py), from the repo root:
//   node web/tests/brand.mjs web/public
// The mark is "Fleet" (src/brand-mark.ts): a prompt chevron and a stack of
// three Ink blue cursors. The wordmark is "dinery" in Be Vietnam Pro Bold
// (src/brand-glyphs.ts). The logo is the two together; see docs/design/DESIGN.md, Brand.
import { writeFileSync, mkdirSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { WORD, WORD_BOX } from "../src/brand-glyphs.ts";
import { FADE, FADE_HINTED, FADE_ON_DARK, GROUND, INK_BLUE, INK_BLUE_ON_DARK, MARK, MARK_16, MARK_32, MARK_BOX, markColours } from "../src/brand-mark.ts";

const out = process.argv[2] ?? "web/public";
const DARK_INK = GROUND; // the chevron and letters on light grounds
const LIGHT_INK = "#FFFFFF"; // on dark grounds

const svg = (box, body, label = true) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}"${label ? ' role="img" aria-label="dinery"' : ""}>${body}</svg>\n`;
// On any ground: the faded cursors let it through. Ink blue on light grounds, the light Ink blue on dark ones.
const mark = (ink) => {
	const [blue, fade] = ink === LIGHT_INK ? [INK_BLUE_ON_DARK, FADE_ON_DARK] : [INK_BLUE, FADE];
	return `<path fill="${ink}" d="${MARK.chevron}"/><path fill="${blue}" fill-opacity="${fade[2]}" d="${MARK.back}"/><path fill="${blue}" fill-opacity="${fade[1]}" d="${MARK.mid}"/><path fill="${blue}" d="${MARK.front}"/>`;
};
// On the near-black tile: solid colours only, which the icon renderers read.
const solid = (paths, fade = FADE) => {
	const c = markColours(GROUND, LIGHT_INK, fade);
	return ["chevron", "back", "mid", "front"].map((k) => `<path fill="${c[k]}" d="${paths[k]}"/>`).join("");
};
const tile = (size, rx, scale) => `<rect width="${size}" height="${size}"${rx ? ` rx="${rx}"` : ""} fill="${GROUND}"/><g transform="translate(${size / 2} ${size / 2}) scale(${+((size / 100) * scale).toFixed(4)}) translate(-50 -50)">${solid(MARK)}</g>`;

// The lockup, in the wordmark's units (1000 per em, baseline at 0): the mark's stack spans the d (its top,
// y 18, at the d's top, 760 up; the front cursor's foot, y 80, on the baseline) and one cursor width (22)
// separates the mark's right edge from the d.
const K = 760 / 62;
const [wx, wy, ww, wh] = WORD_BOX.split(" ").map(Number);
const tx = wx - (92 + 22) * K;
const left = tx + 8 * K;
const LOGO_BOX = [left, wy, wx + ww - left, wh].map((n) => +n.toFixed(2)).join(" ");
const logo = (ink) => `<g transform="translate(${+tx.toFixed(2)} ${+(-80 * K).toFixed(2)}) scale(${+K.toFixed(4)})">${mark(ink)}</g><path fill="${ink}" d="${WORD}"/>`;

const files = {
	"dine-mark.svg": svg(MARK_BOX, mark(DARK_INK)),
	"dine-mark-white.svg": svg(MARK_BOX, mark(LIGHT_INK)),
	"dine-logo.svg": svg(LOGO_BOX, logo(DARK_INK)),
	"dine-logo-white.svg": svg(LOGO_BOX, logo(LIGHT_INK)),
	// favicon.svg is the vector tile: browsers draw it at whatever size the screen needs (32 or 48 device pixels on
	// high-density screens), so it must not be a 16 px grid. favicon-16.svg and favicon-32.svg are hinted to whole
	// pixels and only feed the 16 and 32 px PNGs. The tile is dark in both themes.
	"favicon.svg": svg("0 0 512 512", tile(512, 112, 0.68), false),
	"favicon-16.svg": svg("0 0 16 16", `<rect width="16" height="16" rx="3.6" fill="${GROUND}"/>${solid(MARK_16, FADE_HINTED)}`, false),
	"favicon-32.svg": svg("0 0 32 32", `<rect width="32" height="32" rx="7.2" fill="${GROUND}"/>${solid(MARK_32, FADE_HINTED)}`, false),
	"app-icon.svg": svg("0 0 512 512", tile(512, 0, 0.68), false),
	"app-icon-maskable.svg": svg("0 0 512 512", tile(512, 0, 0.56), false),
	"app-icon-rounded.svg": svg("0 0 512 512", tile(512, 112, 0.68), false),
};
mkdirSync(`${out}/brand`, { recursive: true });
for (const [name, body] of Object.entries(files)) writeFileSync(`${out}/brand/${name}`, body);
execFileSync("python3", ["-I", "scripts/brand-pngs.py"], { stdio: "inherit" });
console.log("brand ready");
