// The app's one segmented control (shadcn's Tabs look): one choice of a few
// on a muted, outlined track, sized to its words; the chosen one sits on a
// raised plate that slides to it. A radio group: arrows move and choose, one
// tab stop; ToggleGroup is its several-at-once twin. On a narrow screen the track scrolls sideways instead of squashing.

import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { segmentKey } from "./segmented-view.ts";
import { hoverFollow } from "./motion";

export interface Segment<V extends string> {
	value: V;
	label: ComponentChildren;
	/** Drawn before the words, at the control's icon size. */
	icon?: ComponentChildren;
	/** The name a screen reader says, for a segment that shows only an icon. */
	name?: string;
	title?: string;
	/** Shown, and heard, but cannot be chosen (an offline machine). */
	disabled?: boolean;
}

/** `fill` shares a full-width row equally; otherwise the control is as wide as its words. */
export function Segmented<V extends string>({ label, value, options, onChange, fill, class: cls }: { label: string; value: V; options: Segment<V>[]; onChange: (v: V) => void; fill?: boolean; class?: string }) {
	const track = useRef<HTMLDivElement>(null);
	const [thumb, setThumb] = useState<{ x: number; y: number; w: number; h: number } | null>(null);
	// A track wider than its room fades at the edge that has more to scroll to.
	const [more, setMore] = useState("");
	const edges = (t: HTMLElement) => setMore(`${t.scrollLeft > 1 ? " more-start" : ""}${t.scrollLeft + t.clientWidth < t.scrollWidth - 1 ? " more-end" : ""}`);
	const at = options.findIndex((o) => o.value === value);
	const stop = at < 0 ? Math.max(0, options.findIndex((o) => !o.disabled)) : at;

	// The plate sits under the chosen segment, measured, so it can slide there.
	useLayoutEffect(() => {
		const t = track.current;
		if (!t) return;
		const measure = () => {
			const b = t.querySelector<HTMLElement>('[aria-checked="true"]');
			setThumb(b ? { x: b.offsetLeft, y: b.offsetTop, w: b.offsetWidth, h: b.offsetHeight } : null);
			// The chosen segment is always in view.
			if (b && (b.offsetLeft < t.scrollLeft || b.offsetLeft + b.offsetWidth > t.scrollLeft + t.clientWidth)) t.scrollLeft = b.offsetLeft - (t.clientWidth - b.offsetWidth) / 2;
			edges(t);
		};
		measure();
		const ro = new ResizeObserver(measure);
		ro.observe(t);
		return () => ro.disconnect();
	}, [value, options.length]);

	return (
		<div
			ref={track}
			role="radiogroup"
			aria-label={label}
			class={`segmented${fill ? " fill" : ""}${thumb ? " measured" : ""}${more}${cls ? ` ${cls}` : ""}`}
			onScroll={(e) => edges(e.currentTarget)}
			{...hoverFollow}
			onKeyDown={(e) => {
				const i = segmentKey(options, at, e.key);
				if (i === null) return;
				e.preventDefault();
				onChange(options[i].value);
				track.current?.querySelectorAll<HTMLElement>('[role="radio"]')[i]?.focus();
			}}
		>
			<span class="tab-hover" aria-hidden="true" />
			{thumb && <span class="segmented-thumb" aria-hidden="true" style={{ transform: `translate(${thumb.x}px, ${thumb.y}px)`, width: thumb.w, height: thumb.h }} />}
			{options.map((o, i) => (
				<button
					key={o.value}
					type="button"
					role="radio"
					aria-checked={o.value === value}
					aria-label={o.name}
					aria-disabled={o.disabled || undefined}
					title={o.title}
					tabIndex={i === stop ? 0 : -1}
					onClick={() => !o.disabled && onChange(o.value)}
				>
					<Face o={o} />
				</button>
			))}
		</div>
	);
}

/** Several independent on/off choices (days of the week, channels) in the same look: each pressed one sits on its own plate. */
export function ToggleGroup<V extends string>({ label, values, options, onToggle, disabled, class: cls }: { label: string; values: V[]; options: Segment<V>[]; onToggle: (v: V) => void; disabled?: boolean; class?: string }) {
	return (
		<div role="group" aria-label={label} class={`segmented multi${cls ? ` ${cls}` : ""}`}>
			{options.map((o) => (
				<button key={o.value} type="button" aria-pressed={values.includes(o.value)} aria-label={o.name} title={o.title} disabled={disabled || o.disabled} onClick={() => onToggle(o.value)}>
					<Face o={o} />
				</button>
			))}
		</div>
	);
}

/** A segment's icon, then its words. */
function Face<V extends string>({ o }: { o: Segment<V> }) {
	return (
		<>
			{o.icon && (
				<span class="seg-icon" aria-hidden="true">
					{o.icon}
				</span>
			)}
			{typeof o.label === "string" ? <span>{o.label}</span> : o.label}
		</>
	);
}
