// Text drawn as Claude Code draws it in a terminal: broken at spaces to the terminal's width, each further line
// indented to sit under the text after the bullet. The demo terminal's scripted lines and its model's streamed reply
// both go through here.

/** A piece of a word: a character one column wide, or an escape sequence taking none. */
type Unit = { s: string; w: number };

/** An escape sequence ends: a CSI at its final byte, an OSC at BEL or ST, any other after its one character. */
const ended = (esc: string) =>
	esc.length > 1 && (esc[1] === "[" ? /[@-~]/.test(esc.at(-1)!) && esc.length > 2 : esc[1] === "]" ? esc.endsWith("\x07") || esc.endsWith("\x1b\\") : true);

/** Text, given in pieces as it streams, written out wrapped to `cols`: a line that runs over goes on `indent` columns
 * in. A word shows once it is whole. A word wider than a whole line starts a line and is written whole, for the
 * terminal to wrap, so a long address stays one link a tap opens from either row. A link (OSC 8) running over a break
 * is closed before it and opened again after the indent. */
export class Wrap {
	private cols: number;
	private out: (s: string) => void;
	private indent: number;
	private col: number;
	/** At the start of a further line: spaces before the next word are dropped, so it lines up under the first. */
	private fresh: boolean;
	/** After a new line in the text: the indent is written once a word follows. */
	private owed = false;
	private word: Unit[] = [];
	private gap = "";
	private esc = "";
	/** The link written and not yet closed, to open again after a break. */
	private link = "";
	/** The cursor starts at `col`; at `indent`, as after a bullet already written, leading spaces are dropped. */
	constructor(cols: number, out: (s: string) => void, indent = 2, col = indent) {
		this.cols = Math.max(cols, indent + 10);
		this.out = out;
		this.indent = indent;
		this.col = col;
		this.fresh = col === indent;
	}
	add(text: string) {
		for (const c of text) {
			if (this.esc || c === "\x1b") {
				this.esc += c;
				if (ended(this.esc)) this.word.push({ s: this.esc, w: 0 }), (this.esc = "");
			} else if (c === "\n") {
				this.flush();
				this.out("\r\n");
				this.col = 0;
				this.owed = this.fresh = true;
				this.gap = "";
			} else if (/\s/.test(c)) {
				this.flush();
				this.gap += " ";
			} else this.word.push({ s: c, w: 1 });
		}
		return this;
	}
	/** Writes the last word; spaces after it are dropped. */
	end() {
		this.flush();
		this.gap = "";
	}
	private flush() {
		const units = this.word;
		this.word = [];
		if (!units.length) return;
		if (this.owed) {
			this.out(" ".repeat(this.indent));
			this.col = this.indent;
			this.owed = false;
		}
		const width = units.reduce((n, u) => n + u.w, 0);
		if (!this.fresh && this.col + this.gap.length + Math.min(width, this.cols - this.indent) > this.cols) this.break();
		const gap = this.fresh ? "" : this.gap;
		this.out(gap);
		this.gap = "";
		this.fresh = false;
		for (const u of units) this.write(u);
		// Past the line's end the terminal goes on in the next row, where the cursor ends up.
		const end = this.col + gap.length + width;
		this.col = end > this.cols ? ((end - 1) % this.cols) + 1 : end;
	}
	private write(u: Unit) {
		const osc8 = u.s.match(/^\x1b\]8;[^;]*;([^\x07\x1b]*)/);
		if (osc8) this.link = osc8[1] ? u.s : "";
		this.out(u.s);
	}
	private break() {
		const close = this.link ? "\x1b]8;;\x07" : "";
		this.out(`${close}\r\n${" ".repeat(this.indent)}${this.link}`);
		this.col = this.indent;
		this.fresh = true;
		this.gap = "";
	}
}

/** One line wrapped to `cols`, a line that runs over going on `indent` columns in. */
export function wrapLine(line: string, cols: number, indent: number): string {
	let s = "";
	new Wrap(cols, (t) => (s += t), indent, 0).add(line).end();
	return s;
}
