// A form section folded to one line: its name and current value, the whole
// row a button that opens it. It opens by itself when something in it needs
// attention, and remembers on this browser whether it was left open.

import type { ComponentChildren } from "preact";
import { useEffect, useId, useState } from "preact/hooks";
import type { Summary } from "./form-summary";
import { Icon } from "./ui";
import "./disclosure.css";

const key = (section: string) => `dine.formOpen.${section}`;

function remembered(section: string): boolean {
	try {
		return localStorage.getItem(key(section)) === "1";
	} catch {
		return false;
	}
}

function remember(section: string, open: boolean) {
	try {
		if (open) localStorage.setItem(key(section), "1");
		else localStorage.removeItem(key(section));
	} catch {}
}

/** `section`: the name its open state is remembered under, shared by New agent and the schedule form. */
/** `open`: start open this time (a section a proposal filled in), without remembering it. `value`: the summary drawn richer than its text (tags in colour). */
export function Disclosure({ section, title, icon, summary, value, children, open: first = false }: { section: string; title: string; icon: ComponentChildren; summary: Summary; value?: ComponentChildren; children: ComponentChildren; open?: boolean }) {
	const [open, setOpen] = useState(() => first || remembered(section) || summary.attention !== null);
	const id = useId();
	// Something new needs attention: open, without changing what is remembered.
	useEffect(() => {
		if (summary.attention) setOpen(true);
	}, [summary.attention]);
	const toggle = () => {
		remember(section, !open);
		setOpen(!open);
	};
	return (
		<div class={`disclosure${open ? " open" : ""}${summary.attention ? " needs" : ""}`} data-section={section}>
			<button type="button" class="disclosure-head" aria-expanded={open} aria-controls={id} onClick={toggle}>
				<span class="disclosure-icon" aria-hidden="true">{icon}</span>
				<span class="disclosure-title">{title}</span>
				<span class="disclosure-value" title={value ? summary.text : undefined}>{value ?? summary.text}</span>
				<span class="disclosure-chevron" aria-hidden="true">
					<Icon.chevron size={16} />
				</span>
			</button>
			{summary.attention && (
				<p class="disclosure-attention">
					<Icon.alert size={16} />
					<span>{summary.attention}</span>
				</p>
			)}
			<div id={id} class="disclosure-body" hidden={!open}>
				{children}
			</div>
		</div>
	);
}
