// The settings row every list of accounts, credentials and connections uses:
// a mark, the name and its details (which wrap freely), then an optional
// switch column and an actions column, each a fixed width, so switches and
// buttons line up from row to row and from page to page.

import type { ComponentChildren, JSX } from "preact";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import { Button, Icon, type IconKind } from "./ui";
import { openGroups, rememberGroup } from "./open-groups";
import { deviceStore } from "./theme";
import "./settings-row.css";
import "./tree.css";

/** A list of settings rows. `toggle` names the switch column in a header (none with `head` false); without it there is no switch column. `tree`: the rows are a card's children, hanging off a line from its mark. */
export function SettingsRows({ toggle, head = true, tree, label, children }: { toggle?: string; head?: boolean; tree?: boolean; label?: string; children: ComponentChildren }) {
	return (
		<div class={`srows${toggle ? " has-toggle" : ""}${toggle && !head ? " no-head" : ""}`}>
			{toggle && head && (
				<div class="srow srow-head" aria-hidden="true">
					<span class="srow-toggle">{toggle}</span>
				</div>
			)}
			<ul class={`srow-list${tree ? " tree-children" : ""}`} aria-label={label}>
				{children}
			</ul>
		</div>
	);
}

/**
 * One row. `actions` are at most two buttons: the secondary one first, the
 * destructive one last, so the last always sits at the right edge. With
 * `details`, the row opens a panel of everything else under it, so the row
 * itself stays one or two lines: its name and line are the button (with the
 * chevron at their right edge, the same place on every row), and a press
 * anywhere else on the row but its switch, buttons and details opens it too.
 */
export function SettingsRow({ mark, title, badges, children, toggle, actions, details, pencil, editor }: { mark: ComponentChildren; title: ComponentChildren; badges?: ComponentChildren; children?: ComponentChildren; toggle?: ComponentChildren; actions?: ComponentChildren; details?: ComponentChildren; pencil?: ComponentChildren; editor?: ComponentChildren }) {
	const [open, setOpen] = useState(false);
	const id = useId();
	const text = (
		<>
			<span class="srow-title">
				<span class="srow-name">{title}</span>
				{badges}
			</span>
			{children}
		</>
	);
	// The row's own controls and its open details keep their presses.
	const press = (e: MouseEvent) => !(e.target as Element).closest("button, a, input, select, textarea, label, .srow-details, .srow-editor") && setOpen(!open);
	return (
		<li class={`srow${details ? " has-more" : ""}${open ? " open" : ""}`} onClick={details ? press : undefined}>
			<span class="srow-mark">{mark}</span>
			{details ? (
				<button type="button" class="srow-main srow-more" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
					<span class="srow-text">{text}</span>
					<span class="srow-chevron" aria-hidden="true">
						<Icon.chevron size={16} />
					</span>
				</button>
			) : (
				<span class="srow-main">{text}</span>
			)}
			{toggle !== undefined && <span class="srow-toggle">{toggle}</span>}
			<span class="srow-actions">
				{pencil}
				{actions}
			</span>
			{details && open && (
				<div id={id} class="srow-details">
					{details}
				</div>
			)}
			{editor && <div class="srow-editor">{editor}</div>}
		</li>
	);
}

/** One line of a row's details: a quiet name, then its value. */
export function Detail({ name, children }: { name: string; children: ComponentChildren }) {
	return (
		<>
			<dt>{name}</dt>
			<dd>{children}</dd>
		</>
	);
}

/** A button that opens a short menu of choices under it. Escape, a click elsewhere or a choice closes it. */
export function MenuButton({ label, icon, items, primary }: { label: string; icon: IconKind; primary?: boolean; items: { key: string; label: string; detail?: string; mark?: ComponentChildren; onSelect: () => void }[] }) {
	const [open, setOpen] = useState(false);
	const wrap = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		const key = (e: KeyboardEvent) => {
			if (e.key === "Escape") return setOpen(false);
			if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
			const all = [...(wrap.current?.querySelectorAll<HTMLButtonElement>("[role=menuitem]") ?? [])];
			const at = all.indexOf(document.activeElement as HTMLButtonElement);
			all[(at + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length]?.focus();
			e.preventDefault();
		};
		addEventListener("pointerdown", away);
		addEventListener("keydown", key);
		wrap.current?.querySelector<HTMLButtonElement>("[role=menuitem]")?.focus();
		return () => {
			removeEventListener("pointerdown", away);
			removeEventListener("keydown", key);
		};
	}, [open]);
	return (
		<div class="pop" ref={wrap}>
			<Button type="button" class={primary ? "btn-primary" : "btn-quiet"} icon={icon} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
				{label}
			</Button>
			{open && (
				<div class="pop-menu" role="menu" aria-label={label}>
					{items.map((i) => (
						<button
							key={i.key}
							type="button"
							role="menuitem"
							class="pop-item"
							onClick={() => {
								setOpen(false);
								i.onSelect();
							}}
						>
							{i.mark && <span class="pop-mark">{i.mark}</span>}
							<span class="pop-text">
								<span>{i.label}</span>
								{i.detail && <small>{i.detail}</small>}
							</span>
						</button>
					))}
				</div>
			)}
		</div>
	);
}

/** Equal-width buttons that wrap as a grid, never a ragged line. */
export function ButtonGroup({ children, label }: { children: ComponentChildren; label?: string }) {
	return (
		<div class="btn-group" role="group" aria-label={label}>
			{children}
		</div>
	);
}

/**
 * A card that folds: its header is one row (mark, name, a summary line, a
 * status, the chevron in a fixed column), its body holds settings rows and
 * nested cards. `nested` draws it as a row inside another card. `badges`
 * sit beside the name (a group's tags). With `remember`, it starts closed
 * unless it was left open on that page, which this browser remembers.
 */
export function SettingsCard({ mark, title, badges, summary, status, nested, defaultOpen = false, remember, children }: { mark: ComponentChildren; title: string; badges?: ComponentChildren; summary?: ComponentChildren; status?: ComponentChildren; nested?: boolean; defaultOpen?: boolean; remember?: { page: string; group: string }; children: ComponentChildren }) {
	const [open, setOpen] = useState(() => (remember ? openGroups(deviceStore, remember.page).has(remember.group) : defaultOpen));
	// Mounted from the first opening on, so folding can animate.
	const [mounted, setMounted] = useState(open);
	const toggle = () => {
		if (remember) rememberGroup(deviceStore, remember.page, remember.group, !open);
		setMounted(true);
		setOpen(!open);
	};
	const id = useId();
	const H = nested ? "h3" : "h2";
	return (
		<section class={`scard${nested ? " scard-nested" : ""}${open ? " open" : ""}`}>
			<H class="scard-heading">
				<button type="button" class="scard-head" aria-expanded={open} aria-controls={id} onClick={toggle}>
					<span class="srow-mark tree-from">{mark}</span>
					<span class="scard-text">
						<span class="scard-name">
							<span class="scard-title">{title}</span>
							{badges}
						</span>
						{summary && <span class="scard-summary">{summary}</span>}
					</span>
					{status && <span class="scard-status">{status}</span>}
					<span class="scard-chevron" aria-hidden="true">
						<Icon.chevron size={16} />
					</span>
				</button>
			</H>
			{mounted && (
				<div id={id} class={`fold${open ? " open" : ""}`} inert={!open} aria-hidden={!open}>
					<div class="fold-in">
						<div class="scard-body">{children}</div>
					</div>
				</div>
			)}
		</section>
	);
}

/** A short state beside a card's name: a dot in its tone, then the words. */
export function Status({ tone, children }: { tone: "ok" | "bad" | "needs" | "off"; children: ComponentChildren }) {
	return <span class={`status-dot is-${tone}`}>{children}</span>;
}

/**
 * A switch row: an optional mark, the name (with its badges) and one line
 * under it, then the switch at the row's right edge. The whole row presses
 * the switch. `type="radio"` makes it one choice of several.
 */
export function ToggleRow({ mark, title, detail, type = "checkbox", ...input }: { mark?: ComponentChildren; title: ComponentChildren; detail?: ComponentChildren; type?: "checkbox" | "radio" } & Omit<JSX.InputHTMLAttributes<HTMLInputElement>, "type" | "title" | "class">) {
	return (
		<label class="toggle">
			{mark}
			<span>
				<strong>{title}</strong>
				{detail && <small>{detail}</small>}
			</span>
			<input type={type} {...(type === "checkbox" ? { class: "switch", role: "switch" } : {})} {...input} />
		</label>
	);
}
