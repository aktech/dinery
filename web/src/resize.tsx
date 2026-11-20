// Resize a sandbox: CPUs, memory and disk, each a row with preset chips and
// a slider that marks what is in use and where a change would restart it.
// The machine plans every move before anything changes, so the footer says
// whether Resize works live or restarts the sandbox (the agents resume).

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { inPlainWords } from "./machine-error";
import { changes, marks, more, note, presets, size, slider, verdict, type Kind } from "./resize-view";
import type { ResizePlan, Resources, Response } from "./types";
import { Button, Icon, toast, useEscape } from "./ui";
import { Segmented } from "./segmented";

const NAMES: Record<Kind, string> = { cpus: "CPUs", memory: "Memory", disk: "Disk" };
const KINDS: Kind[] = ["cpus", "memory", "disk"];

function get(r: Resources, k: Kind): number {
	return (k === "cpus" ? r.cpus : k === "memory" ? r.memory_mib : r.disk_mib) ?? 0;
}

function set(r: Resources, k: Kind, v: number): Resources {
	return k === "cpus" ? { ...r, cpus: v } : k === "memory" ? { ...r, memory_mib: v } : { ...r, disk_mib: v };
}

const show = (k: Kind, v: number) => (k === "cpus" ? String(v) : size(v));

/** Asks the machine; an older one closes the stream, which reads as an error here. */
async function ask(dine: Dine, row: Row, req: Parameters<Dine["request"]>[1]): Promise<ResizePlan> {
	const r: Response = await dine.request(row.machine, req);
	if (r.result === "resize_plan") return r.plan;
	throw new Error(r.result === "error" ? r.message : `Unexpected reply: ${r.result}`);
}

export function ResizePanel({ dine, row, onCancel }: { dine: Dine; row: Row; onCancel?: () => void }) {
	const w = row.workspace;
	const machine = row.machine.name;
	const [base, setBase] = useState<ResizePlan | null>(null);
	const [plan, setPlan] = useState<ResizePlan | null>(null);
	const [target, setTarget] = useState<Resources | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [applying, setApplying] = useState(false);
	const [restarting, setRestarting] = useState(false);
	const asked = useRef(0);
	const p = w.policy;

	// The sizes today, the machine's room and the slider bounds; again after every change.
	useEffect(() => {
		if (!w.resize) return;
		const n = ++asked.current;
		ask(dine, row, { op: "resize_plan", workspace: w.id, resize: { cpus: null, memory_mib: null, disk_mib: null } })
			.then((b) => {
				if (n !== asked.current) return;
				setBase(b);
				setPlan(b);
				setTarget(b.current);
				setError(null);
			})
			.catch((e) => n === asked.current && setError(message(e, machine)));
	}, [row.machine.id, w.id, w.resize, w.state, p.cpus, p.memory_mib, p.disk_mib]);

	// A restart this panel began ends when the sandbox runs again.
	useEffect(() => {
		if (!restarting) return;
		if (w.state === "running") {
			setRestarting(false);
			toast("Resized; the agents resumed");
		} else if (w.state === "failed") {
			setRestarting(false);
			setError(w.detail ?? "The sandbox did not come back after the restart.");
		}
	}, [w.state, restarting]);

	const move = (to: Resources) => {
		if (!base) return;
		setTarget(to);
		const n = ++asked.current;
		const resize = changes(base.current, to);
		setTimeout(() => {
			if (n !== asked.current) return;
			ask(dine, row, { op: "resize_plan", workspace: w.id, resize })
				.then((q) => n === asked.current && (setPlan(q), setError(null)))
				.catch((e) => n === asked.current && setError(message(e, machine)));
		}, 140);
	};

	const apply = async () => {
		if (!base || !target) return;
		setApplying(true);
		setError(null);
		try {
			const done = await ask(dine, row, { op: "resize", workspace: w.id, resize: changes(base.current, target) });
			if (done.how === "restart") setRestarting(true);
			else {
				toast(done.how === "next_start" ? "Saved; it applies when the sandbox starts" : "Resized; the agents kept running");
				onCancel?.();
			}
		} catch (e) {
			setError(message(e, machine));
		} finally {
			setApplying(false);
		}
	};

	if (!w.resize)
		return (
			<div class="resize resize-note">
				<Icon.server size={18} />
				<p>
					{machine} runs an older dine. Update dine on {machine} to resize from here.
				</p>
			</div>
		);
	if (!base || !plan || !target)
		return (
			<div class="resize" aria-busy={!error}>
				{error ? <p class="resize-error" role="alert">{error}</p> : <p class="resize-loading"><span class="spinner" aria-hidden="true" />Asking {machine} for its room</p>}
			</div>
		);

	const busy = applying || restarting || w.state === "restarting";
	const settled = plan.target.cpus === target.cpus && plan.target.memory_mib === target.memory_mib && plan.target.disk_mib === target.disk_mib;
	const v = verdict(plan);
	const moved = Object.values(changes(base.current, target)).some((x) => x !== null);
	const restartNow = restarting || w.state === "restarting";
	const tone = restartNow ? "restart" : v.tone;

	return (
		<div class="resize">
			<div class="resize-rows">
				{KINDS.map((k) =>
					slider(base, k) ? (
						<Size key={k} k={k} base={base} value={get(target, k)} machine={machine} busy={busy} onPick={(n) => move(set(target, k, n))} />
					) : k === "disk" ? (
						<div key={k} class="resize-row">
							<div class="resize-head">
								<span class="resize-label">Disk</span>
							</div>
							<p class="resize-key">Sandboxes on {machine} use its disk directly, with no size of their own.</p>
						</div>
					) : null,
				)}
			</div>
			<div class="resize-foot">
				<p class={`resize-summary tone-${tone}${settled || restartNow ? "" : " pending"}`} role="status">
					{restartNow ? <span class="spinner" aria-hidden="true" /> : <SummaryIcon tone={v.tone} />}
					<span>{restartNow ? `Restarting: ${w.detail ?? "applying the new sizes"}` : v.text}</span>
				</p>
				{!busy && plan.warnings.length > 0 && (
					<ul class="resize-warnings">
						{plan.warnings.map((t) => (
							<li key={t}>{t}</li>
						))}
					</ul>
				)}
				{error && (
					<p class="resize-error" role="alert">
						{error}
					</p>
				)}
				<div class="resize-actions">
					{onCancel ? (
						<Button onClick={onCancel} icon={Icon.close}>
							Cancel
						</Button>
					) : (
						<Button disabled={busy || !moved} onClick={() => move(base.current)}>
							Reset
						</Button>
					)}
					<Button class="btn-primary" disabled={busy || !settled || !v.action} onClick={apply} busy={applying}>
						{applying ? "Resizing" : (v.action ?? "Resize")}
					</Button>
				</div>
			</div>
		</div>
	);
}

/** One size: its name and change, preset chips, a slider for the steps between, and a line about the machine. */
function Size({ k, base, value, machine, busy, onPick }: { k: Kind; base: ResizePlan; value: number; machine: string; busy: boolean; onPick: (v: number) => void }) {
	const s = slider(base, k)!;
	const was = get(base.current, k);
	const m = marks(base, k, s);
	const chips = presets(k, s);
	const info = more(k, base, machine);
	const [open, setOpen] = useState(false);
	const box = useRef<HTMLDivElement>(null);
	const id = `resize-${k}`;
	const at = (x: number) => `${s.max === s.min ? 0 : ((x - s.min) / (s.max - s.min)) * 100}%`;

	// The info card closes on a press anywhere else.
	useEffect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
		document.addEventListener("pointerdown", away);
		return () => document.removeEventListener("pointerdown", away);
	}, [open]);

	return (
		<div class={`resize-row${m.restart !== null && value > m.restart ? " past" : ""}`}>
			<div class="resize-head">
				<label for={id}>{NAMES[k]}</label>
				<output for={id} class="resize-value" aria-live="off">
					{value !== was && (
						<>
							<span class="resize-was">{show(k, was)}</span>
							<span class="resize-to" aria-hidden="true">→</span>
							<span class="visually-hidden">to</span>
						</>
					)}
					<strong class={value !== was ? "changed" : undefined}>{show(k, value)}</strong>
				</output>
			</div>
			{chips.length > 1 && (
				<Segmented
					label={`${NAMES[k]} sizes`}
					class="resize-sizes"
					value={String(value)}
					onChange={(c) => onPick(Number(c))}
					options={chips.map((c) => ({ value: String(c), label: k === "cpus" ? `${c} ${c === 1 ? "CPU" : "CPUs"}` : show(k, c), disabled: busy }))}
				/>
			)}
			<div class="resize-track" style={{ "--at": at(value) }}>
				<span class="resize-rail" aria-hidden="true" />
				{m.restart !== null && (
					<span class={`resize-zone${(m.restart - s.min) / (s.max - s.min) > 0.7 ? " near-end" : ""}`} aria-hidden="true" style={{ left: at(m.restart) }}>
						<small>restarts</small>
					</span>
				)}
				<span class="resize-fill" aria-hidden="true" style={{ width: at(value) }} />
				{m.used !== null && <span class="resize-used" aria-hidden="true" title={`${show(k, m.used)} in use now`} style={{ left: at(m.used) }} />}
				<input id={id} class="resize-range" type="range" min={s.min} max={s.max} step={s.step} value={value} disabled={busy || s.min === s.max} aria-valuetext={show(k, value)} aria-describedby={`${id}-key`} onInput={(e) => onPick(Number(e.currentTarget.value))} />
			</div>
			<div class="resize-key-row" ref={box}>
				<p class="resize-key" id={`${id}-key`}>
					{note(k, base, machine)}
				</p>
				{info.length > 0 && (
					<button
						class="resize-info"
						aria-label={`More about ${machine}'s ${k === "cpus" ? "CPUs" : "memory"}`}
						aria-expanded={open}
						aria-controls={`${id}-more`}
						onClick={() => setOpen(!open)}
						onKeyDown={(e) => {
							if (e.key === "Escape" && open) {
								e.preventDefault();
								e.stopPropagation();
								setOpen(false);
							}
						}}
					>
						<Icon.info size={15} />
					</button>
				)}
				{open && (
					<ul class="resize-more" id={`${id}-more`}>
						{info.map((t) => (
							<li key={t}>{t}</li>
						))}
					</ul>
				)}
			</div>
		</div>
	);
}

function SummaryIcon({ tone }: { tone: ReturnType<typeof verdict>["tone"] }) {
	if (tone === "live") return <Icon.check size={16} />;
	if (tone === "restart") return <Icon.refresh size={16} />;
	if (tone === "refused") return <Icon.alert size={16} />;
	if (tone === "next") return <Icon.clock size={16} />;
	return null;
}

function message(e: unknown, machine: string): string {
	const m = e instanceof Error ? e.message : String(e);
	// An older machine closes the stream on a request it cannot read.
	return /no reply|closed before reply|early eof/i.test(m) ? `${machine} runs an older dine; update it to resize from here.` : inPlainWords(m, machine);
}

/** The panel in a sheet over the agent screen: a popover on desks, from the bottom on phones. */
export function ResizeSheet({ dine, row, onClose, closing }: { dine: Dine; row: Row; onClose: () => void; closing: boolean }) {
	useEscape(onClose);
	const sheet = useRef<HTMLElement>(null);
	// Focus moves into the sheet when it opens and back to what opened it when it closes.
	useEffect(() => {
		const opener = document.activeElement as HTMLElement | null;
		sheet.current?.focus();
		return () => opener?.focus?.();
	}, []);
	return (
		<div class={`menu-wrap${closing ? " closing" : ""}`}>
			<div class="menu-scrim" onClick={onClose} />
			<section
				ref={sheet}
				tabIndex={-1}
				class="resize-sheet"
				role="dialog"
				aria-modal="true"
				aria-labelledby="resize-title"
				// Escape closes it even from a slider, which keeps arrow keys for itself.
				onKeyDown={(e) => {
					if (e.key === "Escape") {
						e.preventDefault();
						onClose();
					}
				}}
			>
				<span class="sheet-grab" aria-hidden="true" />
				<header class="resize-sheet-head">
					<span>
						<strong id="resize-title">Resize sandbox</strong>
						<small>
							{row.workspace.projects.join(", ")} · {row.machine.name}
						</small>
					</span>
					<button class="icon-btn" aria-label="Close" onClick={onClose}>
						<Icon.close size={18} />
					</button>
				</header>
				<ResizePanel dine={dine} row={row} onCancel={onClose} />
			</section>
		</div>
	);
}
