// A filter as a small chip that names what it keeps ("Machine  machine-b, rack"), opening a menu
// under it. `multi` picks any number (a click toggles, the menu stays open); otherwise one, and
// the menu closes. Escape, a click elsewhere or Tab closes it; arrows move between choices.
// The menu is pinned to the screen under the chip, so a row that scrolls sideways (a phone) cannot clip it.

import { useEffect, useRef, useState } from "preact/hooks";
import { chipSummary, menuLeft } from "./filter-chip-text";
import { Icon } from "./ui";

type Choice<V extends string> = { value: V; label: string };

type Props<V extends string> = {
	/** The filter's name, shown dim before its value. */
	label: string;
	icon?: keyof typeof Icon;
	/** No box and no name: the value and a chevron only (a sort menu). */
	quiet?: boolean;
	options: Choice<V>[];
	/** What the chip says when a multi filter keeps everything. */
	all?: string;
	class?: string;
} & ({ multi: true; values: V[]; onToggle: (v: V) => void } | { multi?: false; value: V; onChange: (v: V) => void });

export function FilterChip<V extends string>(p: Props<V>) {
	const [open, setOpen] = useState(false);
	const [at, setAt] = useState<{ top: number; left: number } | null>(null);
	const wrap = useRef<HTMLDivElement>(null);
	const trigger = useRef<HTMLButtonElement>(null);
	const picked = (v: V) => (p.multi ? p.values.includes(v) : p.value === v);
	const summary = p.multi ? chipSummary(p.values, p.options, p.all ?? "All") : (p.options.find((o) => o.value === p.value)?.label ?? "");
	const active = p.multi && p.values.length > 0;

	useEffect(() => {
		if (!open) return;
		const items = () => [...(wrap.current?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]") ?? [])];
		const away = (e: PointerEvent) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		const key = (e: KeyboardEvent) => {
			if (e.key === "Escape") {
				setOpen(false);
				trigger.current?.focus();
				return;
			}
			if (e.key === "Tab") return setOpen(false);
			const all = items();
			const at = all.indexOf(document.activeElement as HTMLButtonElement);
			const to = { ArrowDown: at + 1, ArrowUp: at - 1 + all.length, Home: 0, End: all.length - 1 }[e.key];
			if (to === undefined) return;
			e.preventDefault();
			all[to % all.length]?.focus();
		};
		const place = () => {
			const r = trigger.current!.getBoundingClientRect();
			const w = Math.max(200, wrap.current?.querySelector<HTMLElement>(".fchip-menu")?.offsetWidth ?? 200);
			setAt({ top: r.bottom + 4, left: menuLeft(r.left, w, innerWidth) });
		};
		const shut = (e: Event) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		place();
		addEventListener("pointerdown", away);
		addEventListener("keydown", key);
		addEventListener("resize", shut);
		addEventListener("scroll", shut, true);
		(items().find((b) => b.getAttribute("aria-checked") === "true") ?? items()[0])?.focus();
		return () => {
			removeEventListener("pointerdown", away);
			removeEventListener("keydown", key);
			removeEventListener("resize", shut);
			removeEventListener("scroll", shut, true);
			setAt(null);
		};
	}, [open]);

	const I = p.icon ? Icon[p.icon] : null;
	return (
		<div class={`pop fchip${p.quiet ? " quiet" : ""}${p.class ? ` ${p.class}` : ""}`} ref={wrap}>
			<button type="button" ref={trigger} class={`fchip-btn${active ? " active" : ""}`} aria-haspopup="menu" aria-expanded={open} aria-label={`${p.label}: ${summary}`} onClick={() => setOpen(!open)}>
				{I && <I size={15} />}
				{!p.quiet && <span class="fchip-name">{p.label}</span>}
				<span class="fchip-value">{summary}</span>
				<Icon.chevronDown size={14} />
			</button>
			{open && (
				<div class="pop-menu fchip-menu" role="menu" aria-label={p.label} style={at ? { top: `${at.top}px`, left: `${at.left}px` } : { visibility: "hidden" }}>
					{p.options.map((o) => (
						<button
							key={o.value}
							type="button"
							role={p.multi ? "menuitemcheckbox" : "menuitemradio"}
							aria-checked={picked(o.value)}
							class="pop-item fchip-item"
							onClick={() => {
								if (p.multi) return p.onToggle(o.value);
								p.onChange(o.value);
								setOpen(false);
								trigger.current?.focus();
							}}
						>
							<span class={`fchip-mark${p.multi ? " box" : ""}`} aria-hidden="true">
								{picked(o.value) && <Icon.check size={12} />}
							</span>
							<span>{o.label}</span>
						</button>
					))}
				</div>
			)}
		</div>
	);
}

/** One group inside the Filters menu: pick any number (`multi`), or one. */
export type FilterSection = { label: string; multi: boolean; options: { value: string; label: string }[]; picked: string[]; onPick: (v: string) => void };

/** A "Filters" button that opens one menu with every filter in titled groups; the button counts the filters that keep less than everything. */
export function FiltersButton({ sections, active }: { sections: FilterSection[]; active: number }) {
	const [open, setOpen] = useState(false);
	const [at, setAt] = useState<{ top: number; left: number } | null>(null);
	const wrap = useRef<HTMLDivElement>(null);
	const trigger = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (!open) return;
		const items = () => [...(wrap.current?.querySelectorAll<HTMLButtonElement>("[role^=menuitem]") ?? [])];
		const away = (e: PointerEvent) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		const shut = (e: Event) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		const press = (e: KeyboardEvent) => {
			if (e.key === "Escape") {
				setOpen(false);
				trigger.current?.focus();
				return;
			}
			if (e.key === "Tab") return setOpen(false);
			const all = items();
			const i = all.indexOf(document.activeElement as HTMLButtonElement);
			const to = { ArrowDown: i + 1, ArrowUp: i - 1 + all.length, Home: 0, End: all.length - 1 }[e.key];
			if (to === undefined) return;
			e.preventDefault();
			all[to % all.length]?.focus();
		};
		const r = trigger.current!.getBoundingClientRect();
		setAt({ top: r.bottom + 4, left: Math.max(8, Math.min(r.left, innerWidth - 248)) });
		addEventListener("pointerdown", away);
		addEventListener("keydown", press);
		addEventListener("resize", shut);
		addEventListener("scroll", shut, true);
		items()[0]?.focus();
		return () => {
			removeEventListener("pointerdown", away);
			removeEventListener("keydown", press);
			removeEventListener("resize", shut);
			removeEventListener("scroll", shut, true);
			setAt(null);
		};
	}, [open]);
	return (
		<div class="pop fchip filters" ref={wrap}>
			<button type="button" ref={trigger} class={`fchip-btn${active ? " active" : ""}`} aria-haspopup="menu" aria-expanded={open} aria-label={active ? `Filters, ${active} on` : "Filters"} onClick={() => setOpen(!open)}>
				<Icon.sliders size={15} />
				<span>Filters</span>
				{active > 0 && <span class="filters-n">{active}</span>}
			</button>
			{open && (
				<div class="pop-menu fchip-menu filters-menu" role="menu" aria-label="Filters" style={at ? { top: `${at.top}px`, left: `${at.left}px` } : { visibility: "hidden" }}>
					{sections.map((sec) => (
						<div key={sec.label} class="filters-sec" role="group" aria-label={sec.label}>
							<p class="filters-title">{sec.label}</p>
							{sec.options.map((o) => {
								const on = sec.picked.includes(o.value);
								return (
									<button key={o.value} type="button" role={sec.multi ? "menuitemcheckbox" : "menuitemradio"} aria-checked={on} class="pop-item fchip-item" onClick={() => sec.onPick(o.value)}>
										<span class={`fchip-mark${sec.multi ? " box" : ""}`} aria-hidden="true">
											{on && <Icon.check size={12} />}
										</span>
										<span>{o.label}</span>
									</button>
								);
							})}
						</div>
					))}
				</div>
			)}
		</div>
	);
}
