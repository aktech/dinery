// What voice mode says aloud: an agent's reply, written as Markdown for a
// screen, turned into a few sentences a person can follow by ear. Code,
// diffs and tables stay on screen; the listener hears that they are there.

type Kind = "text" | "code" | "diff" | "table";

const NOTE: Record<Exclude<Kind, "text">, string> = {
	code: "The code is on screen.",
	diff: "The diff is on screen.",
	table: "The table is on screen.",
};

/** A line of a diff: its headers, hunks, and changed lines once a diff began. */
function diffLine(line: string, inDiff: boolean): boolean {
	if (/^(diff --git |--- |\+\+\+ |@@ )/.test(line)) return true;
	return inDiff && /^[-+ ]/.test(line) && line.trim() !== "";
}

/** A line's words without Markdown's marks. */
function plain(line: string): string {
	return line
		.replace(/^\s*#{1,6}\s+/, "")
		.replace(/^\s*(?:[-*+]|\d+[.)])\s+/, "")
		.replace(/^\s*>\s?/, "")
		.replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
		.replace(/https?:\/\/\S+/g, "a link")
		.replace(/(\*\*|__|\*|_|`)(.+?)\1/g, "$2")
		.replace(/(\*\*|__|`)(.+?)\1/g, "$2")
		.replace(/\s+/g, " ")
		.trim();
}

/** Ends a sentence that has no ending of its own. */
function sentence(s: string): string {
	return /[.!?:;]$/.test(s) ? s : `${s}.`;
}

/** How many words voice mode reads of a reply by default: about 20 seconds. */
export const SPOKEN_WORDS = 60;

/** The reply as plain sentences for speech, at most about `maxWords`
 * words, cut at a sentence; a cut reply ends by saying the rest is on screen. */
export function speakable(markdown: string, maxWords = SPOKEN_WORDS): string {
	const parts: string[] = [];
	const at: { last: Kind | null } = { last: null };
	let fence = false;
	const note = (k: Exclude<Kind, "text">) => {
		if (at.last !== k) parts.push(NOTE[k]);
		at.last = k;
	};
	for (const line of markdown.split("\n")) {
		if (/^\s*(```|~~~)/.test(line)) {
			if (!fence) note("code");
			fence = !fence;
			continue;
		}
		if (fence) continue;
		if (diffLine(line, at.last === "diff")) {
			note("diff");
			continue;
		}
		if (/^\s*\|/.test(line)) {
			note("table");
			continue;
		}
		const words = plain(line);
		if (!words) {
			if (at.last === "diff") at.last = null;
			continue;
		}
		parts.push(sentence(words));
		at.last = "text";
	}
	return cut(parts.join(" "), maxWords);
}

function cut(text: string, maxWords: number): string {
	const words = text.split(" ");
	if (words.length <= maxWords) return text;
	const head = words.slice(0, maxWords).join(" ");
	const end = Math.max(head.lastIndexOf(". "), head.lastIndexOf("? "), head.lastIndexOf("! "));
	const kept = end > 0 ? head.slice(0, end + 1) : `${head}...`;
	return `${kept} The rest is on screen.`;
}

/** Lines a terminal agent draws around its reply: its input box and the
 * text typed in it, boxes, borders, key hints and status lines. */
function chrome(line: string): boolean {
	const t = line.trim();
	if (/^[╭╮╰╯│─┌┐└┘├┤━┃\s]+$/.test(t)) return true;
	// Anything inside a box: an input box, a welcome banner, a tool's frame.
	if (/^[│┃▌]/.test(t)) return true;
	// A prompt at the start of the line: the input box of Codex and Gemini.
	if (/^[>❯›]( |$)/.test(line)) return true;
	if (isStatusLine(line)) return true;
	return /^(\? for shortcuts|esc to interrupt|ctrl\+\w+ to|press .* to|\d+% context left)/i.test(t);
}

const SPINNER = /^[⠀-⣿✻✽✶✳✢✺✹✸✷·∗*◐◓◑◒◦○●•⏺]\s*/u;

/** A harness's status, never its reply: a spinner and its word ("✻
 * Reticulating… (12s · esc to interrupt)", "◦ Working (5s • esc to
 * interrupt)", "⠏ Thinking... (esc to cancel)"), token counters, context
 * left, permission modes, key hints and the like, from any harness. */
export function isStatusLine(line: string): boolean {
	const t = line.trim();
	if (!t) return false;
	if (/\b(esc|ctrl\+c|ctrl-c) to (interrupt|cancel|stop)\b/i.test(t)) return true;
	if (/\b\d+(\.\d+)?k?\s+tokens\b|[↑↓]\s*\d/i.test(t)) return true;
	if (/\b\d+% context left\b|context left until auto-compact|auto-compact/i.test(t)) return true;
	if (/accept edits|shift\+tab|bypass permissions|plan mode on|no sandbox|for shortcuts|⏎ send|⌃[A-Z] \w+|type your message|^using: \d+ .*\.md files?$/i.test(t)) return true;
	if (/^>_ /.test(t)) return true;
	// A spinner, or a word alone with an ellipsis: "Crunching…", "✽ Working…".
	const rest = t.replace(SPINNER, "");
	if (/^[A-Z][a-z]+(ing|ed)?( [a-z]+)?(…|\.\.\.)(\s*\(.*\))?$/.test(rest)) return true;
	if (SPINNER.test(t) && /^[A-Z][a-z]+(ing)?\s*\(\d+s\b/.test(rest)) return true;
	// A finished spinner: "✻ Brewed for 3s · done 8:25 PM".
	if (/^[^\p{L}\p{N}\s]{1,2}\s+\p{Lu}\p{Ll}+ for \d+(\.\d+)?\s?(ms|s|m)\b/u.test(t)) return true;
	// Banners, logos, notices and warnings the harness draws, and its badges.
	if (/^[│┃║].*[│┃║]$/.test(t) || /[█▛▜▝▘▗▖▐▌░]{3,}/.test(t) || /^[▎▏⚠]/.test(t)) return true;
	if (/(^|\s)\/(effort|model|login|help|docs|status)\b|\bnotices? hidden\b|\bauto mode on\b/i.test(t)) return true;
	return false;
}

/** A tool call (`⏺ Read(file)`) or a tool's output (`⎿ ...`). */
function toolLine(line: string): boolean {
	const t = line.trim();
	if (/^[⏺●•]?\s*[A-Z][A-Za-z]+\(.*\)\s*$/.test(t) || t.startsWith("⎿") || t.startsWith("└")) return true;
	// Codex's tool calls: "• Ran cargo test", "• Explored", "• Edited src/x.rs".
	return /^[•◦]\s+(Ran|Running|Explored|Exploring|Edited|Editing|Read|Searched|Listed|Updated Plan|Called|Applied|Added|Deleted)\b/.test(t);
}

/** What the agent wrote on its screen after `sent` (the owner's message
 * as it was typed): its text, without tool calls and their output, its
 * input box or key hints. A screen that no longer shows the message gives
 * nothing: what it shows then may be anything, welcome text included. */
export function replyFromScreen(screen: string, sent: string): string {
	const lines = screen.split("\n").map((l) => l.replace(/\s+$/, ""));
	const key = sent.trim().replace(/\s+/g, " ").slice(0, 40);
	let start = -1;
	for (let i = lines.length - 1; i >= 0 && key; i--) {
		if (lines[i].replace(/\s+/g, " ").includes(key)) {
			start = i + 1;
			break;
		}
	}
	if (start < 0) return "";
	// A long message wraps: its other lines are the message too.
	const said = sent.replace(/\s+/g, " ").trim();
	while (start < lines.length && lines[start].trim() && said.includes(lines[start].replace(/\s+/g, " ").trim())) start++;
	const from = lines.slice(start);
	const out: string[] = [];
	let inTool = false;
	for (const l of from) {
		if (chrome(l)) continue;
		if (toolLine(l)) {
			inTool = true;
			continue;
		}
		// A tool's output runs on in indented lines.
		if (inTool && /^\s{2,}/.test(l) && !/^\s*[⏺●•]/.test(l)) continue;
		inTool = false;
		out.push(l.replace(/^\s*[⏺●•✦]\s+/, "").replace(/^\s{1,2}(?=\S)/, ""));
	}
	return out.join("\n").trim();
}

/** The last line of a screen that is the agent's own words, not its
 * chrome, status or tool calls, for a wait with no menu to read. */
export function lastReplyLine(screen: string): string {
	const lines = screen.split("\n").filter((l) => l.trim() && !chrome(l) && !toolLine(l));
	return (lines[lines.length - 1] ?? "").trim().replace(/^[⏺●•✦]\s+/, "");
}

/** Words a turn may speak before voice mode says the rest is on screen. */
export const TURN_WORDS = 120;

const REST = "The rest is on screen.";

/** A sentence's identity, whatever Markdown or a redraw did to it. */
const key = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");

/** Feeds the text of a turn as it grows (from the screen, then the
 * harness's own record) and gives the sentences to speak next: each
 * complete sentence once, never one already said, up to `budget` words. */
export class SpeechFeed {
	private said = new Set<string>();
	private words = 0;
	private full = false;
	private budget: number;

	constructor(budget = TURN_WORDS) {
		this.budget = budget;
	}

	/** The new sentences of `text`; the last one waits until it is
	 * followed by more text or `final`. */
	push(text: string, final: boolean): string[] {
		if (this.full) return [];
		const all = speakable(text, Infinity).match(/[^.!?]+[.!?]+["')\]]*|[^.!?]+$/g) ?? [];
		const sentences = all.map((s) => s.trim()).filter(Boolean);
		if (!final && !/[.!?]["')\]]*\s+$/.test(text)) sentences.pop();
		const out: string[] = [];
		for (const s of sentences) {
			const k = key(s);
			if (!k || this.said.has(k)) continue;
			const n = s.split(/\s+/).length;
			if (this.words + n > this.budget) {
				this.full = true;
				out.push(REST);
				break;
			}
			this.said.add(k);
			this.words += n;
			out.push(s);
		}
		return out;
	}
}

const TOOL_WORDS: Record<string, string> = {
	read: "Reading",
	view: "Reading",
	edit: "Editing",
	multiedit: "Editing",
	update: "Editing",
	write: "Writing",
	create: "Writing",
	bash: "Running",
	shell: "Running",
	run: "Running",
	grep: "Searching",
	glob: "Searching",
	search: "Searching",
	find: "Searching",
	ls: "Looking at the files",
	webfetch: "Fetching a page",
	fetch: "Fetching a page",
	websearch: "Searching the web",
	task: "Starting a helper",
	todowrite: "Updating its plan",
};

/** What a screen line says the agent is doing, in a few words to speak,
 * or null when it says nothing of the kind. Only a tool call (`⏺
 * Read(path)`) counts: a spinner's word ("Reticulating…") is never said. */
export function progressOf(line: string): string | null {
	const t = line.trim();
	const call = t.match(/^[⏺●•]?\s*([A-Z][A-Za-z]+)\((.*)\)$/);
	if (call) {
		const verb = TOOL_WORDS[call[1].toLowerCase()];
		if (!verb) return `Using ${call[1]}`;
		const arg = call[2].trim();
		if (verb === "Running") return `Running ${arg.split(/\s+/).filter((w) => !w.startsWith("-")).slice(0, 2).join(" ")}`.trim();
		if (/^(Reading|Editing|Writing)$/.test(verb) && /^[\w./-]+$/.test(arg)) return `${verb} ${arg.split("/").pop()}`;
		return verb;
	}
	return null;
}

/** A question an agent waits on, with the choices it offers: `key` is
 * what to press to pick one. */
export type Prompt = { question: string; options: { key: string; label: string }[] };

/** A screen line without the box it is drawn in. */
function unboxed(line: string): string {
	return line.replace(/^[\s│┃]+/, "").replace(/[\s│┃]+$/, "");
}

const OPTION = /^(?:[❯›>▶→●]\s*)?(\d+)[.)]\s+(.+)$/;
const YES_NO = /\s*[([]\s*y(?:es)?\s*\/\s*n(?:o)?\s*[)\]]\s*:?\s*$/i;

/** A menu label without its key hint: `Allow (y)` reads `Allow`. */
const label = (s: string) => s.replace(/\s*\((?:\w|esc|enter|tab)\)$/i, "").trim();

/** The question and choices of a screen waiting for an answer: a numbered
 * menu (`❯ 1. Yes`) or a `(y/n)` prompt; null when it shows neither. */
export function promptFromScreen(screen: string): Prompt | null {
	const lines = screen.split("\n").map(unboxed);
	// The last numbered menu on screen.
	let end = -1;
	for (let i = lines.length - 1; i >= 0; i--) {
		if (OPTION.test(lines[i])) {
			end = i;
			break;
		}
	}
	// A menu the agent waits on is the last thing on screen but its frame and hints.
	if (end >= 0 && lines.slice(end + 1).some((l) => l.trim() && !chrome(l) && !/^(esc|enter|↑|↓|tab)\b/i.test(l.trim()))) end = -1;
	if (end >= 0) {
		let start = end;
		while (start > 0 && OPTION.test(lines[start - 1])) start--;
		const options = lines.slice(start, end + 1).map((l) => {
			const m = l.match(OPTION) as RegExpMatchArray;
			return { key: m[1], label: label(m[2]) };
		});
		// The nearest question above the menu, or else its nearest line.
		const above = lines.slice(Math.max(0, start - 8), start).filter((l) => l && !chrome(l));
		const question = [...above].reverse().find((l) => l.endsWith("?")) ?? above[above.length - 1] ?? "";
		return { question, options };
	}
	const last = [...lines].reverse().find((l) => l.trim());
	if (last && YES_NO.test(last)) {
		return {
			question: last.replace(YES_NO, "").trim(),
			options: [
				{ key: "y", label: "Yes" },
				{ key: "n", label: "No" },
			],
		};
	}
	return null;
}

const NUMBERS = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];

const yesNo = (p: Prompt) => p.options.map((o) => o.key).join("") === "yn";

/** A prompt as it is said aloud: its question, then each choice by number. */
export function spokenPrompt(p: Prompt): string {
	const q = p.question ? sentence(p.question) : "";
	if (yesNo(p)) return `${q} Say yes or no.`.trim();
	const choices = p.options.map((o, i) => {
		const n = NUMBERS[Number(o.key)] ?? o.key;
		return `${i === 0 ? n : n[0].toUpperCase() + n.slice(1)}: ${sentence(o.label)}`;
	});
	return `${q} Say ${choices.join(" ")}`.trim();
}

const ORDINALS = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth"];
const FILLER = new Set(["the", "option", "number", "choice", "please", "pick", "choose", "select", "um", "uh", "ok", "okay"]);
const YES = new Set(["yes", "yeah", "yep", "sure", "allow"]);
const NO = new Set(["no", "nope", "deny"]);

const words = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}' ]+/gu, " ").split(/\s+/).filter(Boolean);

/** The key of the choice the owner's words pick, or null when they pick
 * none (then they are a message, not an answer). The words must be the
 * whole answer: "one", "option two", "the first", "yes", or a label. */
export function choiceFor(said: string, options: Prompt["options"]): string | null {
	const all = words(said);
	// "the last one" and "the first one": a trailing "one" after an ordinal is filler.
	const before = all[all.length - 2];
	if (all[all.length - 1] === "one" && (ORDINALS.includes(before) || before === "last")) all.pop();
	const w = all.filter((x) => !FILLER.has(x));
	if (!w.length || !options.length) return null;
	const at = (i: number) => (i >= 0 && i < options.length ? options[i].key : null);
	if (w.length === 1) {
		const x = w[0];
		if (/^\d+$/.test(x)) return options.find((o) => o.key === x)?.key ?? (yesNo({ question: "", options }) ? at(Number(x) - 1) : null);
		if (NUMBERS.includes(x)) return options.find((o) => o.key === String(NUMBERS.indexOf(x)))?.key ?? null;
		if (ORDINALS.includes(x)) return at(ORDINALS.indexOf(x));
		if (x === "last") return at(options.length - 1);
		const yes = YES.has(x);
		if (yes || NO.has(x)) {
			const word = yes ? "yes" : "no";
			const exact = options.find((o) => words(o.label).join(" ") === word);
			return (exact ?? options.find((o) => words(o.label)[0] === word))?.key ?? null;
		}
	}
	// The label's own words, or the start of exactly one label.
	const s = w.join(" ");
	const exact = options.find((o) => words(o.label).join(" ") === s);
	if (exact) return exact.key;
	const starts = options.filter((o) => words(o.label).join(" ").startsWith(s));
	return starts.length === 1 ? starts[0].key : null;
}
