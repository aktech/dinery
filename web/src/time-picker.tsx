// The time and the date-and-time pickers (shadcn's look, in Preact): a button
// like the dropdown's, opening a panel beside it with an hour and a minute
// column, and for a date a month calendar too. They keep "HH:MM" and the
// datetime-local string, so callers stay as they were. Logic: time-picker-view.ts.

import type { ComponentChildren } from "preact";
import { createPortal } from "preact/compat";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { placement } from "./combobox-view.ts";
import { formatLocal, minuteOptions, monthGrid, parseLocal, shiftMonth, whenText, type Local } from "./time-picker-view.ts";
import { Icon } from "./ui";
import "./time-picker.css";

const pad = (n: number) => String(n).padStart(2, "0");
const HOURS = Array.from({ length: 24 }, (_, i) => i);
const WEEKDAYS = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** The panel beside its button, below it or above when only above has room; closes on Escape or a press outside. */
function usePanel(width: number, height: number) {
	const [open, setOpen] = useState(false);
	const [pos, setPos] = useState<{ left: number; top?: number; bottom?: number } | null>(null);
	const trigger = useRef<HTMLButtonElement>(null);
	const pop = useRef<HTMLDivElement>(null);
	const close = (refocus = true) => {
		setOpen(false);
		setPos(null);
		if (refocus) trigger.current?.focus();
	};
	useLayoutEffect(() => {
		if (!open) return;
		const place = () => {
			const r = trigger.current?.getBoundingClientRect();
			if (!r) return;
			const vw = document.documentElement.clientWidth;
			const left = Math.max(8, Math.min(r.left, vw - width - 8));
			const p = placement(r, innerHeight, height);
			setPos(p.above ? { left, bottom: innerHeight - r.top + 4 } : { left, top: r.bottom + 4 });
		};
		place();
		addEventListener("resize", place);
		addEventListener("scroll", place, true);
		return () => {
			removeEventListener("resize", place);
			removeEventListener("scroll", place, true);
		};
	}, [open]);
	useEffect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => {
			const t = e.target as Node;
			if (!pop.current?.contains(t) && !trigger.current?.contains(t)) close(false);
		};
		document.addEventListener("pointerdown", away, true);
		return () => document.removeEventListener("pointerdown", away, true);
	}, [open]);
	return { open, setOpen, pos, trigger, pop, close };
}

function Panel({ p, label, children }: { p: ReturnType<typeof usePanel>; label: string; children: ComponentChildren }) {
	if (!p.open || !p.pos) return null;
	return createPortal(
		<div
			ref={p.pop}
			class={`cbx-pop tp-pop${p.pos.bottom !== undefined ? " above" : ""}`}
			role="dialog"
			aria-label={label}
			style={{ left: p.pos.left, top: p.pos.top, bottom: p.pos.bottom }}
			onKeyDown={(e) => {
				if (e.key === "Escape") {
					// Handled here, so the screen behind does not also go back.
					e.preventDefault();
					e.stopPropagation();
					p.close();
				}
			}}
		>
			{children}
		</div>,
		document.body,
	);
}

/** One scrolling column of numbers; arrows move the choice, Enter is done. The chosen one stays in view. */
function Column({ label, values, value, onChange, onDone, first }: { label: string; values: number[]; value: number; onChange: (v: number) => void; onDone: () => void; first?: boolean }) {
	const col = useRef<HTMLDivElement>(null);
	useLayoutEffect(() => {
		const c = col.current;
		const el = c?.querySelector<HTMLElement>('[aria-selected="true"]');
		if (c && el) c.scrollTop = el.offsetTop - c.clientHeight / 2 + el.offsetHeight / 2;
	}, [value]);
	useEffect(() => {
		if (first) col.current?.focus({ preventScroll: true });
	}, []);
	const at = values.indexOf(value);
	return (
		<div
			ref={col}
			class="tp-col"
			role="listbox"
			aria-label={label}
			tabIndex={0}
			onKeyDown={(e) => {
				const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
				if (step) {
					e.preventDefault();
					onChange(values[(Math.max(0, at) + step + values.length) % values.length]);
				} else if (e.key === "Enter") {
					e.preventDefault();
					onDone();
				} else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
					e.preventDefault();
					const cols = [...(col.current?.parentElement?.querySelectorAll<HTMLElement>(".tp-col") ?? [])];
					cols[(cols.indexOf(col.current!) + (e.key === "ArrowRight" ? 1 : -1) + cols.length) % cols.length]?.focus();
				}
			}}
		>
			{values.map((v) => (
				<div key={v} role="option" aria-selected={v === value} class="tp-cell" onClick={() => onChange(v)}>
					{pad(v)}
				</div>
			))}
		</div>
	);
}

function Clock({ hour, minute, onChange, onDone, focus }: { hour: number; minute: number; onChange: (h: number, m: number) => void; onDone: () => void; focus?: boolean }) {
	return (
		<div class="tp-clock">
			<Column label="Hour" values={HOURS} value={hour} onChange={(h) => onChange(h, minute)} onDone={onDone} first={focus} />
			<span class="tp-colon" aria-hidden="true">
				:
			</span>
			<Column label="Minute" values={minuteOptions(minute)} value={minute} onChange={(m) => onChange(hour, m)} onDone={onDone} />
		</div>
	);
}

/** A time of day, "HH:MM". */
export function TimeField({ id, value, onChange, label = "Time" }: { id?: string; value: string; onChange: (v: string) => void; label?: string }) {
	const p = usePanel(184, 300);
	const [h, m] = value.split(":").map(Number);
	const hour = Number.isFinite(h) ? h : 9;
	const minute = Number.isFinite(m) ? m : 0;
	return (
		<>
			<button ref={p.trigger} id={id} type="button" class="cbx-trigger tp-trigger" aria-haspopup="dialog" aria-expanded={p.open} onClick={() => (p.open ? p.close() : p.setOpen(true))}>
				<Icon.clock size={16} />
				<span class="tp-value">{`${pad(hour)}:${pad(minute)}`}</span>
			</button>
			<Panel p={p} label={label}>
				<Clock hour={hour} minute={minute} onChange={(hh, mm) => onChange(`${pad(hh)}:${pad(mm)}`)} onDone={() => p.close()} focus />
			</Panel>
		</>
	);
}

/** A date and a time, as a datetime-local string ("2026-12-05T18:07"). */
export function DateTimeField({ id, value, onChange, label = "Date and time" }: { id?: string; value: string; onChange: (v: string) => void; label?: string }) {
	const p = usePanel(476, 344);
	const now = new Date();
	const v: Local = parseLocal(value) ?? { year: now.getFullYear(), month: now.getMonth() + 1, day: now.getDate(), hour: now.getHours(), minute: 0 };
	const [shown, setShown] = useState({ year: v.year, month: v.month });
	useEffect(() => {
		if (p.open) setShown({ year: v.year, month: v.month });
	}, [p.open]);
	const set = (part: Partial<Local>) => onChange(formatLocal({ ...v, ...part }));
	const today = { year: now.getFullYear(), month: now.getMonth() + 1, day: now.getDate() };
	const go = (delta: number) => setShown(shiftMonth(shown.year, shown.month, delta));
	return (
		<>
			<button ref={p.trigger} id={id} type="button" class="cbx-trigger tp-trigger" aria-haspopup="dialog" aria-expanded={p.open} onClick={() => (p.open ? p.close() : p.setOpen(true))}>
				<Icon.clock size={16} />
				<span class="tp-value">{whenText(v)}</span>
			</button>
			<Panel p={p} label={label}>
				<div class="tp-date">
					<div class="tp-cal">
						<div class="tp-cal-head">
							<button type="button" class="icon-btn" aria-label="Previous month" onClick={() => go(-1)}>
								<Icon.back size={16} />
							</button>
							<strong aria-live="polite">
								{MONTHS[shown.month - 1]} {shown.year}
							</strong>
							<button type="button" class="icon-btn" aria-label="Next month" onClick={() => go(1)}>
								<Icon.chevron size={16} />
							</button>
						</div>
						<div class="tp-grid" role="grid" aria-label={`${MONTHS[shown.month - 1]} ${shown.year}`}>
							{WEEKDAYS.map((d) => (
								<span key={d} class="tp-wd" role="columnheader">
									{d}
								</span>
							))}
							{monthGrid(shown.year, shown.month)
								.flat()
								.map((c) => {
									const chosen = c.year === v.year && c.month === v.month && c.day === v.day;
									const isToday = c.year === today.year && c.month === today.month && c.day === today.day;
									return (
										<button
											key={`${c.year}-${c.month}-${c.day}`}
											type="button"
											role="gridcell"
											class={`tp-day${c.inMonth ? "" : " out"}${isToday ? " today" : ""}`}
											aria-selected={chosen}
											aria-label={whenText({ ...c, hour: v.hour, minute: v.minute }).split(",")[0]}
											onClick={() => {
												set({ year: c.year, month: c.month, day: c.day });
												if (!c.inMonth) setShown({ year: c.year, month: c.month });
											}}
										>
											{c.day}
										</button>
									);
								})}
						</div>
					</div>
					<Clock hour={v.hour} minute={v.minute} onChange={(hour, minute) => set({ hour, minute })} onDone={() => p.close()} />
				</div>
			</Panel>
		</>
	);
}
