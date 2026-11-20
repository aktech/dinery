// Mermaid diagrams in rendered Markdown (markdown.ts). A ```mermaid block is
// drawn by `draw` (diagram-draw.ts, in the browser) and shown as an <img>
// of the SVG from a data: address: an image never runs script and the SVG
// never becomes part of the page. The blocks are found in markdown-it's own
// output, where raw HTML is off, so no text an agent wrote can pose as one.

/** Draws a diagram's source as SVG markup; throws when it cannot. */
export type Draw = (source: string) => Promise<string>;

const BLOCK = /<pre><code class="language-mermaid">([\s\S]*?)<\/code><\/pre>\n?/g;

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const unescape =(s: string) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&amp;/g, "&");

/** The source without a leading `---` front matter block: diagrams are drawn in dine's own style. */
function withoutFrontMatter(src: string): string {
	return src.replace(/^---[ \t]*\r?\n[\s\S]*?\r?\n---[ \t]*(\r?\n|$)/, "");
}

const base64 = (bytes: Uint8Array) => {
	let bin = "";
	for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
	return btoa(bin);
};

/** `svg` as a data: address an <img> can show. */
const svgImage = (svg: string) => `data:image/svg+xml;base64,${base64(new TextEncoder().encode(svg))}`;

/** The family the drawing's labels are set in: the app's sans. */
export const SANS = "Google Sans";

/**
 * `svg` with the app's sans inside it: an SVG shown as an image loads nothing, so
 * without its own copy of the font its labels would fall back to another face,
 * wider than the one mermaid measured them in, and be cut off. Bold label text
 * is dark red, as in the hand-drawn style.
 */
export function styledSvg(svg: string, woff2: Uint8Array): string {
	const style = `<style>@font-face{font-family:"${SANS}";font-weight:400 600;src:url(data:font/woff2;base64,${base64(woff2)}) format("woff2")}b{color:#7F1D1D;font-weight:500}</style>`;
	return svg.replace(/^(\s*<svg\b[^>]*>)/, `$1${style}`);
}

/** `html` (renderMarkdown's) with each mermaid block replaced by its drawing. */
export async function withDiagrams(html: string, draw: Draw): Promise<string> {
	const blocks = [...html.matchAll(BLOCK)];
	if (!blocks.length) return html;
	// One at a time: mermaid draws in the page and keeps state between drawings.
	const drawn: string[] = [];
	for (const m of blocks) {
		try {
			drawn.push(`<figure class="diagram"><img src="${svgImage(await draw(withoutFrontMatter(unescape(m[1]))))}" alt="Diagram"></figure>\n`);
		} catch (e) {
			const why = (e instanceof Error ? e.message : String(e)).split("\n")[0].slice(0, 200);
			drawn.push(`<div class="diagram-failed">${m[0]}<p class="diagram-error">This diagram could not be drawn: ${esc(why)}</p></div>\n`);
		}
	}
	let i = 0;
	return html.replace(BLOCK, () => drawn[i++]);
}
