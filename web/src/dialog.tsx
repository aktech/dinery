// The app's modal dialog: a card over a dimmed page (a sheet from the bottom
// on phones, bulk.css .bulk-dialog), closed by Escape or a press outside it.
// Focus moves to its `.dialog-initial` element (else the card) when it opens
// and back to what opened it when it closes.

import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";
import { leaveCopy } from "./motion";
import "./bulk.css";

export function Dialog({ titleId, leadId, role = "dialog", class: cls, onClose, children }: { titleId: string; leadId?: string; role?: "dialog" | "alertdialog"; class?: string; onClose: () => void; children: ComponentChildren }) {
	const box = useRef<HTMLElement>(null);
	const wrap = useRef<HTMLDivElement>(null);
	useEffect(() => {
		const opener = document.activeElement as HTMLElement | null;
		(box.current?.querySelector<HTMLElement>(".dialog-initial") ?? box.current)?.focus();
		return () => opener?.focus?.();
	}, []);
	// Closed, it shrinks away (a sheet on a phone slides down) instead of vanishing.
	useLayoutEffect(() => {
		const el = wrap.current;
		return () => el && leaveCopy(el);
	}, []);
	return (
		<div ref={wrap} class="bulk-dialog-wrap">
			<div class="palette-scrim" onClick={onClose} />
			<section
				ref={box}
				tabIndex={-1}
				class={`bulk-dialog${cls ? ` ${cls}` : ""}`}
				role={role}
				aria-modal="true"
				aria-labelledby={titleId}
				aria-describedby={leadId}
				onKeyDown={(e) => {
					if (e.key === "Escape") {
						e.preventDefault();
						e.stopPropagation();
						onClose();
					}
				}}
			>
				{children}
			</section>
		</div>
	);
}
