// Links and touch selection on an xterm.js terminal (term-touch.ts decides what a touch is). xterm.js 6 handles the
// mouse only: on a phone a tap on a link did nothing and a long press selected nothing. Here:
//   a tap on a web address or an OSC 8 hyperlink opens it (`open`), and so does a click with a mouse;
//   a long press selects the word under it (a whole address on a link) and drags on to extend it;
//   two handles adjust the selection, and `onBox` places the app's Copy toolbar over it;
//   a swipe still scrolls (touch-scroll.ts), and a tap elsewhere ends the selection.

import type { IDisposable, Terminal } from "@xterm/xterm";
import { parseOsc8, wantsTab } from "./term-links.ts";
import { linksOnRow, linkAtCell, oscLinkAt, span, touchPress, wordAtCell, type Cell, type LineSource, type OscLink } from "./term-touch.ts";

/** Where the selection sits on screen, in client pixels, for the toolbar. */
export interface SelBox {
	top: number;
	bottom: number;
	left: number;
	right: number;
}

export interface TermTouch {
	/** Ends the touch selection (and xterm's). */
	clear(): void;
	/** Selects everything the terminal holds. */
	selectAll(): void;
	dispose(): void;
}

/** The terminal's buffer, row by row, as term-touch.ts reads it. */
function lines(xterm: Terminal): LineSource {
	return {
		line(y) {
			const l = xterm.buffer.active.getLine(y);
			if (!l) return undefined;
			const cells: { chars: string; width: number }[] = [];
			for (let x = 0; x < xterm.cols; x++) {
				const c = l.getCell(x);
				cells.push({ chars: c?.getChars() ?? "", width: c?.getWidth() ?? 1 });
			}
			return { wrapped: l.isWrapped, cells };
		},
	};
}

/** Remembers where OSC 8 hyperlinks were written. A marker keeps a row's place as history scrolls off the top; the
 * alternate screen takes no markers, so its rows are numbers, forgotten when the screen changes. */
function trackOscLinks(xterm: Terminal): { at(cell: Cell): string | null } & IDisposable {
	type Pos = { x: number; line: () => number; dispose: () => void };
	const here = (): Pos => {
		const b = xterm.buffer.active;
		const x = b.cursorX;
		if (b.type === "normal") {
			const m = xterm.registerMarker(0);
			return { x, line: () => m.line, dispose: () => m.dispose() };
		}
		const y = b.baseY + b.cursorY;
		return { x, line: () => y, dispose: () => {} };
	};
	let open: { url: string; start: Pos } | null = null;
	let links: { url: string; start: Pos; end: Pos }[] = [];
	const osc = xterm.parser.registerOscHandler(8, (data) => {
		const url = parseOsc8(data);
		if (open) links.push({ url: open.url, start: open.start, end: here() });
		if (links.length > 500) links.shift()?.start.dispose();
		open = url ? { url, start: here() } : null;
		// xterm's own handler still draws it, and opens it on a mouse click (linkHandler).
		return false;
	});
	const forget = xterm.buffer.onBufferChange(() => {
		links = links.filter((k) => k.start.line() >= 0 && xterm.buffer.active.type === "normal");
	});
	return {
		at(cell) {
			const known: OscLink[] = links.filter((k) => k.start.line() >= 0 && k.end.line() >= 0).map((k) => ({ url: k.url, start: { x: k.start.x, y: k.start.line() }, end: { x: k.end.x, y: k.end.line() } }));
			return oscLinkAt(known, cell);
		},
		dispose() {
			osc.dispose();
			forget.dispose();
			for (const k of links) (k.start.dispose(), k.end.dispose());
		},
	};
}

export function attachTermTouch(el: HTMLElement, xterm: Terminal, { open, onBox }: { open: (url: string, tab: boolean) => void; onBox: (box: SelBox | null) => void }): TermTouch {
	const src = lines(xterm);
	const osc = trackOscLinks(xterm);
	// A click with a mouse: web addresses get xterm's underline on hover; OSC 8 links go through linkHandler.
	const provider = xterm.registerLinkProvider({
		provideLinks(n, done) {
			const found = linksOnRow(src, n - 1).map((k) => ({
				range: { start: { x: k.start.x + 1, y: k.start.y + 1 }, end: { x: k.end.x + 1, y: k.end.y + 1 } },
				text: k.url,
				activate: (e: MouseEvent, url: string) => open(url, wantsTab(e)),
			}));
			done(found.length ? found : undefined);
		},
	});
	xterm.options.linkHandler = { activate: (e, url) => open(url, wantsTab(e)) };

	const geom = () => {
		const r = (xterm.element?.querySelector(".xterm-screen") ?? el).getBoundingClientRect();
		return { r, cw: r.width / xterm.cols, ch: r.height / xterm.rows };
	};
	const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));
	const cellAt = (cx: number, cy: number): Cell => {
		const { r, cw, ch } = geom();
		return { x: clamp(Math.floor((cx - r.left) / cw), 0, xterm.cols - 1), y: clamp(Math.floor((cy - r.top) / ch), 0, xterm.rows - 1) + xterm.buffer.active.viewportY };
	};

	// The selection: `a` where it began, `b` where it was dragged to, either way round.
	let sel: { a: Cell; b: Cell } | null = null;
	const ordered = () => (sel ? (sel.a.y < sel.b.y || (sel.a.y === sel.b.y && sel.a.x <= sel.b.x) ? [sel.a, sel.b] : [sel.b, sel.a]) : null);
	const handles = (["start", "end"] as const).map((side) => {
		const h = document.createElement("div");
		h.className = `tsel-handle tsel-${side}`;
		h.setAttribute("aria-hidden", "true");
		h.hidden = true;
		el.appendChild(h);
		return h;
	});
	let lastBox = "";
	const draw = () => {
		const ends = ordered();
		const { r, cw, ch } = geom();
		const top = xterm.buffer.active.viewportY;
		const place = (h: HTMLElement, c: Cell | undefined, right: boolean) => {
			const row = c ? c.y - top : -1;
			h.hidden = !c || row < 0 || row >= xterm.rows;
			if (h.hidden || !c) return;
			h.style.left = `${r.left + (c.x + (right ? 1 : 0)) * cw}px`;
			h.style.top = `${r.top + row * ch}px`;
			h.style.height = `${ch}px`;
		};
		place(handles[0], ends?.[0], false);
		place(handles[1], ends?.[1], true);
		const box = ends && {
			top: r.top + clamp(ends[0].y - top, 0, xterm.rows) * ch,
			bottom: r.top + clamp(ends[1].y - top + 1, 0, xterm.rows) * ch,
			left: r.left,
			right: r.right,
		};
		const key = JSON.stringify(box);
		if (key !== lastBox) {
			lastBox = key;
			onBox(box);
		}
	};
	const apply = () => {
		if (!sel) return;
		const s = span(sel.a, sel.b, xterm.cols);
		xterm.select(s.col, s.row, s.length);
		draw();
	};
	const clear = () => {
		sel = null;
		xterm.clearSelection();
		draw();
	};

	const press = touchPress();
	let timer: ReturnType<typeof setTimeout> | undefined;
	let from: Cell | null = null;
	let holding = false;
	const onStart = (e: TouchEvent) => {
		clearTimeout(timer);
		holding = false;
		// A handle drags itself (onHandle).
		if (e.touches.length !== 1 || (e.target as Element).closest?.(".tsel-handle")) return void (from = null);
		const t = e.touches[0];
		press.start(t.clientX, t.clientY, performance.now());
		from = cellAt(t.clientX, t.clientY);
		timer = setTimeout(() => {
			if (!from || !press.held(performance.now())) return;
			const word = wordAtCell(src, from);
			sel = word ? { a: word.start, b: word.end } : { a: from, b: from };
			holding = true;
			navigator.vibrate?.(10);
			apply();
		}, 450);
	};
	const onMove = (e: TouchEvent) => {
		const t = e.touches[0];
		if (!t || !from) return;
		if (holding && sel) {
			// The long press goes on as a drag: it extends the selection, and the swipe does not scroll.
			e.preventDefault();
			e.stopPropagation();
			sel.b = cellAt(t.clientX, t.clientY);
			return apply();
		}
		if (press.move(t.clientX, t.clientY)) clearTimeout(timer);
	};
	const onEnd = (e: TouchEvent) => {
		clearTimeout(timer);
		if (!from || e.touches.length) return;
		const kind = holding ? "hold" : press.end(performance.now());
		const cell = from;
		from = null;
		holding = false;
		if (kind === "hold") {
			// No click, menu or keyboard after a long press.
			if (e.cancelable) e.preventDefault();
			return;
		}
		if (kind !== "tap") return;
		const url = osc.at(cell) ?? linkAtCell(src, cell)?.url ?? null;
		if (sel) {
			// A tap ends the selection, as anywhere on iOS; one on a link opens it too.
			if (e.cancelable) e.preventDefault();
			clear();
		} else if (url && e.cancelable) e.preventDefault();
		if (url) open(url, false);
	};
	// The long press is the terminal's: no browser menu over it.
	const onMenu = (e: Event) => {
		if (sel || holding) e.preventDefault();
	};
	const onHandle = (i: 0 | 1) => (e: TouchEvent) => {
		e.preventDefault();
		e.stopPropagation();
		const t = e.touches[0];
		if (!t || !sel) return;
		const ends = ordered()!;
		// The dragged end moves; the other stays where it is. The finger sits below the knob, a row under the text.
		sel = { a: ends[1 - i], b: cellAt(t.clientX, t.clientY - geom().ch) };
		apply();
	};
	const stop = (e: Event) => e.stopPropagation();
	const drags = handles.map((h, i) => {
		const move = onHandle(i as 0 | 1);
		h.addEventListener("touchstart", stop, { passive: true });
		h.addEventListener("touchmove", move, { passive: false });
		h.addEventListener("touchend", stop);
		return () => {
			h.removeEventListener("touchstart", stop);
			h.removeEventListener("touchmove", move);
			h.removeEventListener("touchend", stop);
			h.remove();
		};
	});
	// Capture: these run before touch-scroll.ts's own listeners on the same element, so a drag can keep them from scrolling.
	el.addEventListener("touchstart", onStart, { capture: true, passive: true });
	el.addEventListener("touchmove", onMove, { capture: true, passive: false });
	el.addEventListener("touchend", onEnd, { capture: true });
	el.addEventListener("touchcancel", onEnd, { capture: true });
	el.addEventListener("contextmenu", onMenu, { capture: true });
	const watch = [
		xterm.onScroll(draw),
		xterm.onResize(draw),
		xterm.onRender(() => sel && draw()),
		// xterm drops its selection on its own (typing, a mouse press): the handles go with it.
		xterm.onSelectionChange(() => {
			if (sel && !xterm.hasSelection()) {
				sel = null;
				draw();
			}
		}),
	];
	return {
		clear,
		selectAll() {
			const b = xterm.buffer.active;
			sel = { a: { x: 0, y: 0 }, b: { x: xterm.cols - 1, y: b.length - 1 } };
			apply();
		},
		dispose() {
			clearTimeout(timer);
			el.removeEventListener("touchstart", onStart, { capture: true });
			el.removeEventListener("touchmove", onMove, { capture: true });
			el.removeEventListener("touchend", onEnd, { capture: true });
			el.removeEventListener("touchcancel", onEnd, { capture: true });
			el.removeEventListener("contextmenu", onMenu, { capture: true });
			for (const d of drags) d();
			for (const w of watch) w.dispose();
			provider.dispose();
			osc.dispose();
		},
	};
}
