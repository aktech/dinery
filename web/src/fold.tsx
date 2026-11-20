// A section that folds: a chevron, its title and a count in the header, its
// body hidden until asked for. Long lists start folded and get a filter.
// After javo's More and Folded (ui/src/components).

import type { ComponentChildren } from "preact";
import { useId, useState } from "preact/hooks";
import { Icon } from "./ui";

/** Lists longer than this start folded and get a filter field. */
export const LONG = 8;

export function Fold({ title, icon, count, note, defaultOpen = true, children }: { title: string; icon: ComponentChildren; count?: number; note?: ComponentChildren; defaultOpen?: boolean; children: ComponentChildren }) {
	const [open, setOpen] = useState(defaultOpen);
	// Mounted from the first opening on, so folding can animate.
	const [mounted, setMounted] = useState(defaultOpen);
	const id = useId();
	return (
		<section class="section fold-section">
			<div class="section-head fold-head">
				<h2>
					<button type="button" class="more-toggle" aria-expanded={open} aria-controls={id} onClick={() => (setMounted(true), setOpen(!open))}>
						<span class={`more-chevron${open ? " open" : ""}`} aria-hidden="true">
							<Icon.chevron size={15} />
						</span>
						<span class="fold-icon">{icon}</span>
						{title}
						{count !== undefined && <span class="fold-count">{count}</span>}
					</button>
				</h2>
				{note}
			</div>
			{mounted && (
				<div id={id} class={`fold${open ? " open" : ""}`} inert={!open} aria-hidden={!open}>
					<div class="fold-in">
						<div class="fold-stack">{children}</div>
					</div>
				</div>
			)}
		</section>
	);
}

/** The items matching what is typed, and the field to type it in once the list is long. */
export function useFilter<T>(items: T[], textOf: (t: T) => string, label: string): { shown: T[]; field: ComponentChildren } {
	const [q, setQ] = useState("");
	const needle = q.trim().toLowerCase();
	const shown = needle ? items.filter((t) => textOf(t).toLowerCase().includes(needle)) : items;
	const field =
		items.length > LONG ? (
			<div class="fold-filter">
				<input class="input" type="search" aria-label={label} placeholder={`Filter ${items.length} ${label.toLowerCase()}`} value={q} onInput={(e) => setQ(e.currentTarget.value)} autoCapitalize="off" autoCorrect="off" spellcheck={false} />
				{needle && <span class="hint">{shown.length === 0 ? "Nothing matches." : `${shown.length} of ${items.length}`}</span>}
			</div>
		) : null;
	return { shown, field };
}
