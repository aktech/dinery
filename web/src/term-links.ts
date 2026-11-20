// Links in a terminal's output: web addresses an agent prints (a PR, a docs page, a dev server's
// http://localhost:5173) and OSC 8 hyperlinks. Only http and https ever open.

export interface FoundLink {
	url: string;
	/** Index of its first character in the text. */
	start: number;
	/** Index just past its last character. */
	end: number;
}

const URL_RE = /https?:\/\/[^\s"'<>`]+/g;
const TRAILING = /[.,;:!?'"]$/;
const PAIRS: Record<string, string> = { ")": "(", "]": "[", "}": "{" };

const count = (s: string, c: string) => s.split(c).length - 1;

/** Drops punctuation that ends the sentence, and a closing bracket the address does not open. */
function trim(url: string): string {
	for (;;) {
		const last = url.at(-1) ?? "";
		if (TRAILING.test(last)) url = url.slice(0, -1);
		else if (last in PAIRS && count(url, last) > count(url, PAIRS[last])) url = url.slice(0, -1);
		else return url;
	}
}

/** Every http(s) address in `text`, where it starts and ends. */
export function findLinks(text: string): FoundLink[] {
	const out: FoundLink[] = [];
	for (const m of text.matchAll(URL_RE)) {
		const url = trim(m[0]);
		if (!/^https?:\/\/[^/?#]+/.test(url)) continue;
		out.push({ url, start: m.index, end: m.index + url.length });
	}
	return out;
}

/** The link covering character `i` of `text`, if any. */
export const linkAt = (text: string, i: number): FoundLink | null => findLinks(text).find((l) => i >= l.start && i < l.end) ?? null;

export type LinkTarget = { kind: "preview"; port: number } | { kind: "web"; url: string };

const LOCAL = new Set(["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"]);

/** Where a tapped link goes: a local address is the sandbox's own server, opened as its preview; any other http(s) address
 * opens in the browser. Anything else (javascript:, file:, ...) opens nothing. */
export function linkTarget(url: string): LinkTarget | null {
	let u: URL;
	try {
		u = new URL(url);
	} catch {
		return null;
	}
	if (u.protocol !== "http:" && u.protocol !== "https:") return null;
	if (LOCAL.has(u.hostname)) return { kind: "preview", port: u.port ? Number(u.port) : u.protocol === "https:" ? 443 : 80 };
	return { kind: "web", url: u.href };
}

/** The address an OSC 8 sequence (`params;uri`) opens a link to, or null when it closes one. */
export function parseOsc8(data: string): string | null {
	const i = data.indexOf(";");
	const uri = i < 0 ? "" : data.slice(i + 1);
	return uri === "" ? null : uri;
}
