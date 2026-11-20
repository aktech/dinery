import type { Terminal } from "@xterm/xterm";
import { SIZE } from "./terminal-type.ts";

/** What a swipe needs from the terminal. */
export interface ScrollView {
	/** CSS pixels of one row. */
	rowHeight(): number;
	buffer(): "normal" | "alternate";
	/** The mouse reporting the program turned on ("none" when off). */
	mouse(): string;
	/** Moves the terminal's own history by `n` lines (negative is back). */
	scrollLines(n: number): void;
	/** `n` wheel steps (negative is up) at a point on screen, handled as a mouse wheel would be. */
	wheel(n: number, x: number, y: number): void;
}

/**
 * Turns one finger's vertical travel into scrolling, as a mouse wheel would
 * scroll: a plain program's history moves in the terminal itself; a program
 * that uses the alternate screen or the mouse (Pi, Codex, opencode) owns
 * its history, so it gets wheel steps, which xterm sends to it as mouse
 * reports, or as arrow keys when its mouse reporting is off.
 */
export function touchScroller(view: ScrollView) {
	let last: number | null = null;
	let travel = 0;
	return {
		start(y: number) {
			last = y;
			travel = 0;
		},
		move(x: number, y: number) {
			if (last === null) return;
			travel += last - y;
			last = y;
			const lines = Math.trunc(travel / view.rowHeight());
			if (lines === 0) return;
			travel -= lines * view.rowHeight();
			if (view.buffer() === "normal" && view.mouse() === "none") view.scrollLines(lines);
			else view.wheel(lines, x, y);
		},
		end() {
			last = null;
		},
	};
}

/** What a pinch needs: the text size now, and a way to set it (on this device). */
export interface ZoomView {
	size(): number;
	setSize(n: number): void;
}

/** Turns two fingers spreading or closing into a text size in proportion to their distance, in whole pixels, within
 * the sizes a terminal takes. */
export function pinchZoom(view: ZoomView) {
	let from: { size: number; dist: number } | null = null;
	return {
		start(dist: number) {
			from = dist > 0 ? { size: view.size(), dist } : null;
		},
		move(dist: number) {
			if (!from) return;
			const next = Math.min(SIZE.max, Math.max(SIZE.min, Math.round((from.size * dist) / from.dist)));
			if (next !== Math.round(view.size())) view.setSize(next);
		},
		end() {
			from = null;
		},
	};
}

/**
 * Scrolls `xterm` with one-finger swipes on `el`, and sizes its text with a two-finger pinch; xterm.js 6 handles the
 * mouse wheel but no touch. Returns a function that removes the listeners.
 */
export function attachTouchScroll(el: HTMLElement, xterm: Terminal, zoom: ZoomView): () => void {
	const pinch = pinchZoom(zoom);
	const apart = (e: TouchEvent) => (e.touches.length === 2 ? Math.hypot(e.touches[0].clientX - e.touches[1].clientX, e.touches[0].clientY - e.touches[1].clientY) : null);
	const s = touchScroller({
		rowHeight: () => (xterm.element?.querySelector(".xterm-screen")?.clientHeight ?? 0) / xterm.rows || 16,
		buffer: () => xterm.buffer.active.type,
		mouse: () => xterm.modes.mouseTrackingMode,
		scrollLines: (n) => xterm.scrollLines(n),
		wheel: (n, x, y) => {
			for (let i = 0; i < Math.abs(n); i++) {
				xterm.element?.dispatchEvent(new WheelEvent("wheel", { deltaY: Math.sign(n), deltaMode: WheelEvent.DOM_DELTA_LINE, clientX: x, clientY: y, bubbles: true, cancelable: true }));
			}
		},
	});
	const one = (e: TouchEvent) => (e.touches.length === 1 ? e.touches[0] : null);
	const onStart = (e: TouchEvent) => {
		const t = one(e);
		if (t) s.start(t.clientY);
		else s.end();
		const d = apart(e);
		if (d !== null) pinch.start(d);
		else pinch.end();
	};
	const onMove = (e: TouchEvent) => {
		const d = apart(e);
		if (d !== null) {
			// Two fingers size the terminal's text, not the page.
			e.preventDefault();
			return pinch.move(d);
		}
		const t = one(e);
		if (!t) return s.end();
		// The swipe is the terminal's, not the page's.
		e.preventDefault();
		s.move(t.clientX, t.clientY);
	};
	const onEnd = (e: TouchEvent) => {
		s.end();
		if (e.touches.length < 2) pinch.end();
	};
	// Safari zooms the page on its own pinch gesture: the terminal's text takes it instead.
	const noPageZoom = (e: Event) => e.preventDefault();
	el.addEventListener("gesturestart", noPageZoom);
	el.addEventListener("touchstart", onStart, { passive: true });
	el.addEventListener("touchmove", onMove, { passive: false });
	el.addEventListener("touchend", onEnd);
	el.addEventListener("touchcancel", onEnd);
	return () => {
		el.removeEventListener("touchstart", onStart);
		el.removeEventListener("touchmove", onMove);
		el.removeEventListener("touchend", onEnd);
		el.removeEventListener("touchcancel", onEnd);
		el.removeEventListener("gesturestart", noPageZoom);
	};
}
