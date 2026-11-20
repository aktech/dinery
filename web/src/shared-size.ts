// One viewer's side of an agent's PTY, which every viewer of the agent shares
// (a desktop and a phone, two tabs). The PTY takes the size of the viewer
// that acted last (attached, typed, focused, was laid out anew), as tmux
// does. The session tells every viewer each new size in line with its
// output, and this viewer's grid follows it, so each redraw lands at the
// size the program drew it for, not at this viewer's own. A session from
// before sizes were told never says one: the grid follows this viewer's box.

import type { Term } from "./transport";

export type Grid = { cols: number; rows: number };

/** This viewer's own box, its grid, and the stream to ask the session on. */
export type SizeIo = { own(): Grid | undefined; grid(g: Grid): void; send(g: Grid): void };

const same = (a: Grid | null, b: Grid) => !!a && a.cols === b.cols && a.rows === b.rows;

export class SharedSize {
	/** The size the session last told on this stream, or null until it tells one. */
	private told: Grid | null = null;
	/** What this viewer last asked for. */
	private asked: Grid | null = null;
	/** What the grid was last set to. */
	private shown: Grid | null = null;

	private io: SizeIo;

	constructor(io: SizeIo) {
		this.io = io;
	}

	/** A new stream is open: until its session tells a size, it may be one that never does. */
	opened(): void {
		this.told = this.asked = this.shown = null;
	}

	/** The session's size, from here in its output on. */
	heard(g: Grid): void {
		this.told = g;
		this.asked = null;
		this.set(g);
	}

	/** This viewer acted: the PTY takes its size. */
	claim(): void {
		const g = this.io.own();
		if (!g) return;
		if (!this.told) {
			if (same(this.shown, g)) return;
			this.set(g);
			this.io.send(g);
		} else if (!same(this.told, g) && !same(this.asked, g)) {
			this.asked = g;
			this.io.send(g);
		}
	}

	private set(g: Grid) {
		this.shown = g;
		this.io.grid(g);
	}
}

/** The stream, with every write (keys, the message box, pasted paths) taking the terminal at this viewer's size first. */
export function claiming(t: Term, size: SharedSize): Term {
	return {
		next: () => t.next(),
		write: (bytes) => {
			size.claim();
			return t.write(bytes);
		},
		resize: (cols, rows) => t.resize(cols, rows),
		close: () => t.close(),
	};
}
