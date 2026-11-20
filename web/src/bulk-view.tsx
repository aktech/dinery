// Picking several agents at once and stopping or deleting them together: the
// shared selection, the checkbox on each row, the bar that appears while
// anything is picked, and the one confirmation a bulk delete asks for.

import type { JSX } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { deleteBrief, may, plan, runLimited, summary, type BulkOp, type Me, type Plan, type Target } from "./bulk";
import { deleteWarning } from "./lifecycle";
import { inPlainWords } from "./machine-error";
import { lineIndex, rows, type Row } from "./model";
import { click, extend, none, prune, rowKey, selectAll, tally, type Selection } from "./selection";
import { ConfirmButton } from "./confirm";
import { Dialog } from "./dialog";
import { checkLoss, losesWork, type Check } from "./lifecycle-menu";
import { Button, Icon, LineBadge, toast, typing } from "./ui";
import "./bulk.css";

/** Requests in flight at once across the fleet. */
const LIMIT = 4;
const LONG_PRESS_MS = 500;

export interface Bulk {
	sel: Selection;
	/** On a phone after a long press: taps pick rows instead of opening them. */
	mode: boolean;
	click: (order: readonly string[], key: string, shift: boolean) => void;
	all: (order: readonly string[]) => void;
	/** Unpicks `keys`, as after they were acted on. */
	drop: (keys: Iterable<string>) => void;
	enter: (key: string) => void;
	set: (s: Selection) => void;
	clear: () => void;
}

/** The selection, kept to rows that still exist. */
export function useBulk(dine: Dine): Bulk {
	const [sel, setSel] = useState<Selection>(none);
	const [mode, setMode] = useState(false);
	const present = rows(dine).map(rowKey);
	// Agents that disappear leave the selection; the rest survive any update.
	useEffect(() => setSel((s) => prune(s, present)), [present.join("\n")]);
	useEffect(() => {
		if (mode && sel.keys.size === 0) setMode(false);
	}, [mode, sel]);
	return {
		sel,
		mode,
		click: (order, key, shift) => setSel((s) => click(s, order, key, { shift })),
		all: (order) => setSel((s) => selectAll(s, order)),
		drop: (keys) => {
			const gone = new Set(keys);
			setSel((s) => ({ keys: new Set([...s.keys].filter((k) => !gone.has(k))), anchor: s.anchor }));
		},
		enter: (key) => {
			setMode(true);
			setSel((s) => (s.keys.has(key) ? s : click(s, [], key, {})));
		},
		set: setSel,
		clear: () => {
			setSel(none);
			setMode(false);
		},
	};
}

let pressTimer: ReturnType<typeof setTimeout> | undefined;
let pressAt: { x: number; y: number } | null = null;
let longPressed = false;

/** A row that opens on a click, and picks instead with Cmd, Ctrl or Shift, in selection mode, or after a long press. */
export function pickable(bulk: Bulk, order: readonly string[], key: string, open: () => void): JSX.HTMLAttributes<HTMLButtonElement> & { "data-key": string } {
	const cancel = () => {
		clearTimeout(pressTimer);
		pressAt = null;
	};
	return {
		"data-key": key,
		"aria-selected": bulk.sel.keys.size > 0 ? bulk.sel.keys.has(key) : undefined,
		onMouseDown: (e) => {
			// Shift+click would also select the text between the rows.
			if (e.shiftKey) e.preventDefault();
		},
		onClick: (e) => {
			if (longPressed) {
				longPressed = false;
				return e.preventDefault();
			}
			if (e.shiftKey || e.metaKey || e.ctrlKey || bulk.mode) {
				e.preventDefault();
				return bulk.click(order, key, e.shiftKey);
			}
			open();
		},
		onPointerDown: (e) => {
			if (e.pointerType !== "touch") return;
			longPressed = false;
			pressAt = { x: e.clientX, y: e.clientY };
			clearTimeout(pressTimer);
			pressTimer = setTimeout(() => {
				longPressed = true;
				pressAt = null;
				if (bulk.mode) bulk.click(order, key, false);
				else bulk.enter(key);
				navigator.vibrate?.(10);
			}, LONG_PRESS_MS);
		},
		onPointerMove: (e) => {
			if (pressAt && Math.hypot(e.clientX - pressAt.x, e.clientY - pressAt.y) > 10) cancel();
		},
		onPointerUp: cancel,
		onPointerCancel: cancel,
		onContextMenu: (e) => {
			// A long press on a phone opens no menu.
			if (pressAt || longPressed) e.preventDefault();
		},
	};
}

/** The checkbox over a row's logo: shown on hover, and on every row once anything is picked. */
export function PickBox({ bulk, order, k, label }: { bulk: Bulk; order: readonly string[]; k: string; label: string }) {
	return (
		<input
			type="checkbox"
			class="pick"
			tabIndex={-1}
			checked={bulk.sel.keys.has(k)}
			aria-label={`Select ${label}`}
			onClick={(e) => {
				e.stopPropagation();
				bulk.click(order, k, e.shiftKey);
			}}
		/>
	);
}

/** Picks every row the list shows, or clears them. */
export function PickAll({ bulk, order }: { bulk: Bulk; order: readonly string[] }) {
	const t = tally(bulk.sel, order);
	const box = useRef<HTMLInputElement>(null);
	useEffect(() => {
		if (box.current) box.current.indeterminate = t === "some";
	}, [t]);
	if (order.length === 0) return null;
	return (
		<label class={`pick-all${bulk.sel.keys.size ? " on" : ""}`}>
			<input ref={box} type="checkbox" class="pick" checked={t === "all"} onClick={() => bulk.all(order)} />
			<span>{t === "all" ? "Clear" : "Select all"}</span>
		</label>
	);
}

/** The keys of the rows in the list that holds `el`, in screen order. */
function orderAround(el: Element | null): string[] {
	const scope = el?.closest("[data-pick-scope]");
	return scope ? [...scope.querySelectorAll<HTMLElement>("[data-key]")].map((x) => x.dataset.key!) : [];
}

/** Escape clears; Cmd or Ctrl+A picks the whole list; Space toggles the focused row; Shift+Arrow extends. */
export function useBulkKeys(bulk: Bulk, off: boolean) {
	useEffect(() => {
		const down = (e: KeyboardEvent) => {
			// A checkbox takes no typing: the keys below still apply on one.
			if (off || (typing(e.target) && !(e.target instanceof HTMLInputElement && e.target.type === "checkbox"))) return;
			const row = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-key]");
			if (e.key === "Escape" && bulk.sel.keys.size) {
				e.preventDefault();
				return bulk.clear();
			}
			if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "a") {
				const list = orderAround(row ?? document.querySelector("main[data-pick-scope]"));
				if (!list.length) return;
				e.preventDefault();
				return bulk.set({ keys: new Set([...bulk.sel.keys, ...list]), anchor: bulk.sel.anchor });
			}
			if (!row) return;
			if (e.key === " " && !e.metaKey && !e.ctrlKey && !e.altKey) {
				e.preventDefault();
				return bulk.click(orderAround(row), row.dataset.key!, e.shiftKey);
			}
			if (e.shiftKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
				e.preventDefault();
				const order = orderAround(row);
				const r = extend(bulk.sel, order, row.dataset.key!, e.key === "ArrowDown" ? 1 : -1);
				bulk.set(r.sel);
				const next = row.closest("[data-pick-scope]")?.querySelector<HTMLElement>(`[data-key="${CSS.escape(r.focus)}"]`);
				next?.focus();
				next?.scrollIntoView({ block: "nearest" });
			}
		};
		// A button clicks on Space's release; the row was toggled on the press.
		const up = (e: KeyboardEvent) => {
			if (e.key === " " && (e.target as HTMLElement | null)?.closest?.("[data-key]")) e.preventDefault();
		};
		window.addEventListener("keydown", down);
		window.addEventListener("keyup", up);
		return () => {
			window.removeEventListener("keydown", down);
			window.removeEventListener("keyup", up);
		};
	}, [bulk.sel, off]);
}

/** What `me` says on each machine; a machine that has not said lets its own checks decide. */
function useMe(dine: Dine): Map<string, Me> {
	const [me, setMe] = useState<Map<string, Me>>(new Map());
	const online = [...dine.states.values()].filter((s) => s.link === "online");
	useEffect(() => {
		for (const s of online) {
			if (me.has(s.machine.id)) continue;
			dine
				.request(s.machine, { op: "me" })
				.then((r) => r.result === "me" && setMe((m) => new Map(m).set(s.machine.id, { email: r.email, role: r.role })))
				.catch(() => {});
		}
	}, [online.map((s) => s.machine.id).join()]);
	return me;
}

const VERB: Record<BulkOp, string> = { stop_agent: "Stopping", stop: "Stopping", remove: "Deleting" };

/** The bar while anything is picked: the count, the actions, Clear. On a phone the count and Cancel sit on top. */
export function BulkBar({ dine, bulk }: { dine: Dine; bulk: Bulk }) {
	const me = useMe(dine);
	const [run, setRun] = useState<{ op: BulkOp; done: number; total: number } | null>(null);
	const [asking, setAsking] = useState(false);
	const picked = rows(dine).filter((r) => bulk.sel.keys.has(rowKey(r)));
	const linkOf = (m: string) => dine.states.get(m)?.link ?? "offline";
	const allowed = (r: Row) => may(r, me.get(r.machine.id));
	const plans: Record<BulkOp, Plan> = {
		stop_agent: plan(picked, "stop_agent", linkOf, allowed),
		stop: plan(picked, "stop", linkOf, allowed),
		remove: plan(picked, "remove", linkOf, allowed),
	};
	useEffect(() => {
		if (!picked.length) setAsking(false);
	}, [picked.length]);
	if (!picked.length && !bulk.mode) return null;

	const go = async (op: BulkOp) => {
		setAsking(false);
		const p = plans[op];
		setRun({ op, done: 0, total: p.targets.length });
		const results = await runLimited(p.targets, LIMIT, async (t) => {
			const r = await dine.act(t.row, op);
			setRun((x) => x && { ...x, done: x.done + 1 });
			return r.ok ? { target: t, ok: true as const } : { target: t, ok: false as const, error: inPlainWords(r.error, t.row.machine.name) };
		});
		const s = summary(op, results);
		const keep = new Set(s.keep);
		// What went through leaves the selection; failures stay for a retry.
		bulk.drop(p.targets.flatMap((t) => t.rows).filter((k) => !keep.has(k)));
		setRun(null);
		toast(s.text, s.tone);
	};
	const why = (op: BulkOp) => (plans[op].targets.length ? undefined : (plans[op].skipped[0]?.reason ?? undefined));
	const n = picked.length;
	return (
		<>
			<div class="bulk-bar" role="region" aria-label="Selected agents">
				<div class="bulk-top">
					<strong class="bulk-count" aria-live="polite">
						{run ? `${VERB[run.op]} ${run.done} of ${run.total}` : `${n} selected`}
					</strong>
					<Button class="btn-quiet bulk-done" onClick={bulk.clear} icon={Icon.close}>
						Cancel
					</Button>
				</div>
				<div class="bulk-actions">
					<ConfirmButton class="btn-quiet bulk-act" disabled={!!run || !plans.stop_agent.targets.length} label={`Stop ${plans.stop_agent.targets.length} agents`} confirm={`Stop ${plans.stop_agent.targets.length}?`} onConfirm={() => void go("stop_agent")} icon={Icon.stop}>
						<span title={why("stop_agent")}>Stop agents</span>
						{plans.stop_agent.targets.length !== n && <b>{plans.stop_agent.targets.length}</b>}
					</ConfirmButton>
					<Button class="btn-quiet bulk-act" disabled={!!run || !plans.stop.targets.length} title={why("stop")} onClick={() => void go("stop")} icon={Icon.power}>
						Stop sandboxes {plans.stop.targets.length !== n && <b>{plans.stop.targets.length}</b>}
					</Button>
					<Button class="btn-danger btn-quiet bulk-act bulk-delete" disabled={!!run || !plans.remove.targets.length} title={why("remove")} onClick={() => setAsking(true)} icon={Icon.trash}>
						Delete sandboxes {plans.remove.targets.length !== n && <b>{plans.remove.targets.length}</b>}
					</Button>
					<Button class="btn-quiet bulk-clear" title="Clear the selection (Esc)" aria-label="Clear the selection" onClick={bulk.clear} icon={Icon.close} />
				</div>
			</div>
			{asking && <DeleteDialog dine={dine} p={plans.remove} stopInstead={plans.stop_agent.targets.length} selected={bulk.sel.keys} onCancel={() => setAsking(false)} onDelete={() => void go("remove")} onStop={() => void go("stop_agent")} />}
		</>
	);
}

/** Asks each sandbox what a delete would lose, a few at a time. */
function useChecks(dine: Dine, targets: Target[]): Map<string, Check> {
	const [checks, setChecks] = useState<Map<string, Check>>(() => new Map(targets.map((t) => [t.key, "checking"])));
	useEffect(() => {
		let live = true;
		const set = (k: string, c: Check) => live && setChecks((m) => new Map(m).set(k, c));
		void runLimited(targets, LIMIT, (t) => checkLoss(dine, t.row).then((c) => set(t.key, c)));
		return () => {
			live = false;
		};
	}, []);
	return checks;
}

const agentsWord = (n: number) => (n === 1 ? "1 agent" : `${n} agents`);

/** The one confirmation: which sandboxes go, what runs in them now, and what work would be lost. */
function DeleteDialog({ dine, p, stopInstead, selected, onCancel, onDelete, onStop }: { dine: Dine; p: Plan; stopInstead: number; selected: ReadonlySet<string>; onCancel: () => void; onDelete: () => void; onStop: () => void }) {
	const brief = deleteBrief(p.targets, selected);
	const checks = useChecks(dine, p.targets);
	const n = brief.length;
	const agents = brief.reduce((s, b) => s + b.agents, 0);
	const shared = brief.filter((b) => b.unselected > 0);
	return (
		<Dialog role="alertdialog" titleId="bulk-dialog-title" leadId="bulk-dialog-lead" onClose={onCancel}>
			<h2 id="bulk-dialog-title">{n === 1 ? `Delete the sandbox ${brief[0].name}?` : `Delete ${n} sandboxes?`}</h2>
			<p id="bulk-dialog-lead" class="lead">
				{n === 1 ? "Its" : "Their"} disk{n === 1 ? "" : "s"}, projects and {agentsWord(agents)} go. Uncommitted work in {n === 1 ? "it" : "them"} is lost, and this cannot be undone.
			</p>
			<ul class="bulk-list">
				{brief.map((b) => {
					const c = checks.get(b.target.key);
					return (
						<li key={b.target.key}>
							<span class="bulk-name">
								<strong>{b.name}</strong>
								<LineBadge name={b.machine} line={lineIndex(dine, b.target.row.machine.id)} os={dine.states.get(b.target.row.machine.id)?.os} />
							</span>
							{b.working && <span class="bulk-flag working">Working now</span>}
							{b.unselected > 0 && <span class="bulk-flag">Also ends {agentsWord(b.unselected)} you did not select</span>}
							{b.shells > 0 && <span class="bulk-flag">Also closes {b.shells === 1 ? "1 shell" : `${b.shells} shells`}</span>}
							<small class={c && losesWork(c) ? "lossy" : ""}>{deleteWarning(c ?? "checking")}</small>
						</li>
					);
				})}
			</ul>
			{shared.length > 0 && stopInstead > 0 && <p class="hint">To end only the agents you selected and keep {shared.length === 1 ? "that sandbox" : "those sandboxes"}, stop them instead.</p>}
			{p.skipped.length > 0 && (
				<p class="hint">
					Not deleted: {p.skipped.map((s) => `${s.row.workspace.projects.join(", ") || s.row.workspace.name} (${s.reason.replace(/\.$/, "")})`).join(", ")}.
				</p>
			)}
			<div class="bulk-dialog-foot">
				<Button class="dialog-initial" onClick={onCancel} icon={Icon.close}>
					Cancel
				</Button>
				{shared.length > 0 && stopInstead > 0 && (
					<Button onClick={onStop} icon={Icon.stop}>
						Stop {agentsWord(stopInstead)} instead
					</Button>
				)}
				<Button class="btn-danger bulk-dialog-delete" onClick={onDelete} icon={Icon.trash}>
					{n === 1 ? "Delete sandbox" : `Delete ${n} sandboxes`}
				</Button>
			</div>
		</Dialog>
	);
}
