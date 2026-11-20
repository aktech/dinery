// Text cut to one line, with a way to read all of it: a tip on mouse hover,
// and for the agent screen's prompt, a button that opens the header to show it.
// Where the tip opens is in full-text-view.ts.

import { useEffect, useRef, useState } from "preact/hooks";
import { tipPlacement } from "./full-text-view.ts";
import { typing } from "./ui";

const SHOW_MS = 350;
const HIDE_MS = 150;

type Spot = ReturnType<typeof tipPlacement>;

/** Whether `el` shows less than `text`: cut at its edge, or a line break folded away. */
const clipped = (el: HTMLElement, text: string) => el.scrollWidth > el.clientWidth + 1 || text.trim().includes("\n");

/** One line of `text` that, hovered with a mouse while it does not fit, shows all of it in a tip. */
export function ClippedText({ text, class: cls, off }: { text: string; class?: string; off?: boolean }) {
	const ref = useRef<HTMLSpanElement>(null);
	const tipRef = useRef<HTMLSpanElement>(null);
	const timer = useRef<number | undefined>(undefined);
	const [spot, setSpot] = useState<Spot | null>(null);

	const later = (f: () => void, ms: number) => {
		clearTimeout(timer.current);
		timer.current = window.setTimeout(f, ms);
	};
	const hide = () => {
		clearTimeout(timer.current);
		setSpot(null);
	};
	useEffect(() => () => clearTimeout(timer.current), []);
	useEffect(() => {
		if (off) hide();
	}, [off]);
	useEffect(() => {
		if (!spot) return;
		const tip = tipRef.current;
		if (tip && "showPopover" in tip && !tip.matches(":popover-open")) tip.showPopover();
		// A tip left behind by a scroll would point at nothing.
		const away = (e: Event) => {
			if (!(e.target instanceof Node && tipRef.current?.contains(e.target))) hide();
		};
		const esc = (e: KeyboardEvent) => e.key === "Escape" && hide();
		window.addEventListener("scroll", away, true);
		window.addEventListener("resize", hide);
		window.addEventListener("keydown", esc);
		return () => {
			window.removeEventListener("scroll", away, true);
			window.removeEventListener("resize", hide);
			window.removeEventListener("keydown", esc);
		};
	}, [spot]);

	const enter = (e: PointerEvent) => {
		if (e.pointerType !== "mouse" || off) return;
		if (spot) return clearTimeout(timer.current);
		later(() => {
			const el = ref.current;
			if (!el || !clipped(el, text)) return;
			const r = el.getBoundingClientRect();
			setSpot(tipPlacement(r, { width: document.documentElement.clientWidth, height: window.innerHeight }));
		}, SHOW_MS);
	};

	return (
		<span ref={ref} class={cls} onPointerEnter={enter} onPointerLeave={() => later(() => setSpot(null), HIDE_MS)}>
			{text}
			{spot && (
				<span
					ref={tipRef}
					class="full-tip"
					popover="manual"
					aria-hidden="true"
					style={{ left: `${spot.left}px`, top: spot.top === undefined ? "auto" : `${spot.top}px`, bottom: spot.bottom === undefined ? "auto" : `${spot.bottom}px`, width: `${spot.width}px`, maxHeight: `${spot.maxHeight}px` }}
					// The tip sits inside its text's row: a click on it must not open the row.
					onClick={(e) => e.stopPropagation()}
				>
					{text.trim()}
				</span>
			)}
		</span>
	);
}

/** The agent screen's prompt line: one line with a tip on hover; pressed, a
 * panel opens under the header with the whole prompt, and pressing again or Escape closes it. */
export function PromptLine({ text }: { text: string }) {
	const [open, setOpen] = useState(false);
	useEffect(() => setOpen(false), [text]);
	useEffect(() => {
		if (!open) return;
		// Capture, so going back on Escape does not also run.
		const on = (e: KeyboardEvent) => {
			if (e.key !== "Escape" || e.defaultPrevented || typing(e.target)) return;
			e.preventDefault();
			e.stopPropagation();
			setOpen(false);
		};
		window.addEventListener("keydown", on, true);
		return () => window.removeEventListener("keydown", on, true);
	}, [open]);
	return (
		<>
			<button type="button" class={`term-prompt${open ? " open" : ""}`} aria-expanded={open} aria-controls="term-prompt-full" onClick={() => setOpen(!open)}>
				<ClippedText class="term-prompt-line" text={text} off={open} />
			</button>
			{open && (
				<div id="term-prompt-full" class="term-prompt-full" role="region" aria-label="Prompt">
					{text.trim()}
				</div>
			)}
		</>
	);
}
