// A sandbox's CPU and memory: a live readout in the agent page's status bar (its
// top bar on a phone) that opens its history over the terminal (a popover, a
// sheet on a phone): live to all of it, with a crosshair through both charts;
// and a compact cell for the agents list.

import "./vitals.css";
import { Meter } from "./meter";
import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { Dialog } from "./dialog";
import type { Row } from "./model";
import { Segmented } from "./segmented";
import type { HostUsage, Vitals, VitalsEvent, WorkspaceInfo } from "./types";
import { Icon } from "./ui";
import { axisTicks, fromUsage, hover, joinWithin, latest, limitOf, loadPanel, marks, popoverBox, merge, oomTicks, RANGES, rangeFacts, rangeQuery, rangeSpan, reading, readout, savePanel, shown, spark, stepTo, toneSpans, valueTicks, WINDOW_MS, type Mark, type Range, type Reading } from "./vitals.ts";
import { size } from "./resize-view.ts";

/** Any width: the readout counts the kills oomTicks places, it draws none. */
const W = 120;

/** What a `vitals` answer carries, live or for a range. */
interface History {
	samples: Vitals[];
	ooms: number[];
	events: VitalsEvent[];
	every_ms: number;
	step_ms?: number;
	kept_from_ms?: number;
}

const toHistory = (r: Extract<Awaited<ReturnType<Dine["request"]>>, { result: "vitals" }>): History => ({ samples: r.samples, ooms: r.ooms, events: r.events ?? [], every_ms: r.every_ms, step_ms: r.step_ms, kept_from_ms: r.kept_from_ms });

/** The last 15 minutes of a sandbox: the machine's history, asked for on open and after each reconnect, then each usage sample. */
function useVitals(dine: Dine, row: Row) {
	const m = dine.states.get(row.machine.id);
	const online = m?.link === "online";
	const id = row.workspace.id;
	const [hist, setHist] = useState<History | null>(null);
	const [live, setLive] = useState<Vitals[]>([]);
	useEffect(() => {
		setHist(null);
		setLive([]);
	}, [id]);
	useEffect(() => {
		if (!online) return;
		let gone = false;
		// A machine from before this answers with an error: the strip then fills from the usage stream alone.
		dine
			.request(row.machine, { op: "vitals", workspace: id })
			.then((r) => {
				if (!gone && r.result === "vitals" && r.workspace === id) setHist(toHistory(r));
			})
			.catch(() => {});
		return () => void (gone = true);
	}, [online, id]);
	const usage = m?.usage;
	useEffect(() => {
		const s = usage?.sandboxes.find((x) => x.workspace === id);
		if (!s) return;
		const now = Date.now();
		setLive((l) => merge(l, [fromUsage(s, now)], now));
	}, [usage, id]);
	const now = Date.now();
	const samples = merge(hist?.samples ?? [], live, now);
	const ooms = [...(hist?.ooms ?? []), ...(row.workspace.oom ? [row.workspace.oom.at_ms] : [])];
	const live15: History = { samples, ooms, events: hist?.events ?? [], every_ms: hist?.every_ms ?? 0, step_ms: 0 };
	return { samples, ooms, now, gapMs: joinWithin({ every_ms: hist?.every_ms ?? 0 }), live: live15 };
}

/** How often an open range asks again, so its right edge keeps up. */
const REFRESH_MS = 60_000;
/** Points asked for: about one per two pixels of a wide graph. */
const POINTS = 600;

/** A range's history from the machine: null while it is asked for, "error" when it could not answer. */
function useRange(dine: Dine, row: Row, range: Range): History | null | "error" {
	const [got, setGot] = useState<{ range: Range; h: History | "error" } | null>(null);
	const id = row.workspace.id;
	useEffect(() => {
		if (range === "live") return;
		let gone = false;
		const ask = () =>
			dine
				.request(row.machine, { op: "vitals", workspace: id, ...rangeQuery(range, Date.now(), POINTS) })
				.then((r) => !gone && setGot({ range, h: r.result === "vitals" ? toHistory(r) : "error" }))
				.catch(() => !gone && setGot({ range, h: "error" }));
		void ask();
		const t = setInterval(ask, REFRESH_MS);
		return () => {
			gone = true;
			clearInterval(t);
		};
	}, [range, id]);
	return got?.range === range ? got.h : null;
}

const at = (t: number) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const when = (t: number) => new Date(t).toLocaleString([], { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

/** This device's storage, touched only inside calls, so a blocked one throws where loadPanel and savePanel catch it. */
const device = { getItem: (k: string) => localStorage.getItem(k), setItem: (k: string, v: string) => localStorage.setItem(k, v) };

/** At or under this width the agent page has no footer: the readout sits in its top bar and the history opens as a sheet. */
export const PHONE = "(max-width: 760px)";

/** The popover's most: wide enough for the charts beside the legend and events. */
const POP = { width: 760, height: 460 };

/**
 * The agent page's live CPU and memory, a status-bar item like an editor's memory indicator: in the footer wider than a
 * phone (`place` "foot"), in the top bar on one ("bar"). Memory turns amber and red near its limit; a kill in the last
 * 15 minutes is marked. Pressing it opens the history over the terminal (a popover above it, a sheet on a phone), so
 * opening, closing and new readings never change the terminal's size. Mount one per page: the caller picks the place.
 */
export function VitalsReadout({ dine, row, place }: { dine: Dine; row: Row; place: "foot" | "bar" }) {
	const v = useVitals(dine, row);
	const [range, setRange] = useState(() => loadPanel(device).range);
	const [open, setOpen] = useState(false);
	const btn = useRef<HTMLButtonElement>(null);
	const pick = (next: Range) => {
		setRange(next);
		savePanel(device, { open: false, range: next });
	};
	const close = (refocus = true) => {
		setOpen(false);
		if (refocus) btn.current?.focus();
	};
	const last = v.samples[v.samples.length - 1] ?? null;
	if (!last) return null;
	const r = reading(last, row.workspace.policy.memory_mib);
	const tone = r.memory?.tone ?? "ok";
	const kills = oomTicks(v.ooms, v.now - WINDOW_MS, v.now, W).length;
	const newest = Math.max(0, ...v.ooms);
	const memLabel = r.memory ? `memory ${r.memory.text.replace(" / ", " of ")}, ${Math.round(r.memory.fraction * 100)}% of its limit${tone === "ok" ? "" : tone === "warn" ? ", nearing it" : ", nearly full"}` : "memory not measured";
	const oomLabel = kills ? `, ${kills === 1 ? "an out-of-memory kill" : `${kills} out-of-memory kills`} in the last 15 minutes, the last at ${at(newest)}` : "";
	const id = `vt-history-${row.workspace.id}`;
	const body = <HistoryView dine={dine} row={row} live={v.live} range={range} onRange={pick} />;
	const bar = (
		<Meter value={r.memory?.fraction ?? null} />
	);
	return (
		<>
			<button
				ref={btn}
				type="button"
				class={`vt-rb ${place} tone-${tone}${open ? " open" : ""}`}
				aria-haspopup="dialog"
				aria-expanded={open}
				aria-label={`CPU ${r.cpu ? r.cpu.text : "not measured"}, ${memLabel}${oomLabel}. CPU and memory history`}
				title={kills ? `CPU and memory history. Out-of-memory kill at ${at(newest)}` : "CPU and memory history"}
				onClick={() => (open ? close() : setOpen(true))}
			>
				{place === "foot" ? (
					<span class="vt-rb-in" aria-hidden="true">
						<span class="vt-rb-cpu">
							<span class="vt-rb-key">CPU</span>
							<span class="vt-rb-num">{r.cpu?.text ?? "..."}</span>
						</span>
						<span class="vt-rb-mem">
							<span class="vt-rb-key">Mem</span>
							{bar}
							<span class="vt-rb-val">{r.memory?.text ?? "..."}</span>
						</span>
						{kills > 0 && (
							<span class="vt-rb-oom">
								<i />
								OOM
							</span>
						)}
					</span>
				) : (
					<span class="vt-rb-in" aria-hidden="true">
						<span class="vt-rb-val">{r.memory?.used ?? "..."}</span>
						{bar}
						{kills > 0 && <i class="vt-rb-dot" />}
					</span>
				)}
			</button>
			{open && place === "foot" && (
				<Popover id={id} anchor={btn} onClose={close}>
					{body}
				</Popover>
			)}
			{open && place === "bar" && <VitalsSheet dine={dine} row={row} onClose={() => close()} />}
		</>
	);
}

/** The CPU and memory history as a sheet over the page, a phone's way to show it. */
export function VitalsSheet({ dine, row, onClose }: { dine: Dine; row: Row; onClose: () => void }) {
	const v = useVitals(dine, row);
	const [range, setRange] = useState(() => loadPanel(device).range);
	const pick = (next: Range) => {
		setRange(next);
		savePanel(device, { open: false, range: next });
	};
	const id = `vt-history-${row.workspace.id}`;
	return (
		<Dialog titleId={`${id}-title`} class="vt-dialog" onClose={onClose}>
			<div class="vt-dialog-head">
				<h2 id={`${id}-title`}>CPU and memory</h2>
				<button type="button" class="icon-btn dialog-initial" aria-label="Close" onClick={onClose}>
					<Icon.close />
				</button>
			</div>
			<HistoryView dine={dine} row={row} live={v.live} range={range} onRange={pick} />
		</Dialog>
	);
}

/** The memory in use, as a menu item states it beside its name, toned near the limit and marked after a kill. */
export function MemoryValue({ dine, row }: { dine: Dine; row: Row }) {
	const v = useVitals(dine, row);
	const last = v.samples[v.samples.length - 1] ?? null;
	if (!last) return null;
	const r = reading(last, row.workspace.policy.memory_mib);
	const kills = oomTicks(v.ooms, v.now - WINDOW_MS, v.now, W).length;
	return (
		<span class={`vt-menu-val tone-${r.memory?.tone ?? "ok"}`}>
			{r.memory?.used ?? "..."}
			{kills > 0 && <i class="vt-rb-dot" />}
		</span>
	);
}

/**
 * The history over the page, above its anchor (fixed, so it takes no room in the footer it sits in and nothing moves;
 * kept inside the agent screen for its night colours): Escape
 * or the anchor closes it and gives the anchor back the keyboard; a press anywhere else closes it.
 */
function Popover({ id, anchor, onClose, children }: { id: string; anchor: { current: HTMLElement | null }; onClose: (refocus?: boolean) => void; children: ComponentChildren }) {
	const box = useRef<HTMLElement>(null);
	const place = () => {
		const a = anchor.current?.getBoundingClientRect();
		return a ? popoverBox(a, { width: innerWidth, height: innerHeight }, POP) : null;
	};
	const [at, setAt] = useState(place);
	useEffect(() => {
		box.current?.focus();
		const move = () => setAt(place());
		const away = (e: PointerEvent) => {
			const t = e.target as Node;
			if (!box.current?.contains(t) && !anchor.current?.contains(t)) onClose(false);
		};
		addEventListener("resize", move);
		document.addEventListener("pointerdown", away, true);
		return () => {
			removeEventListener("resize", move);
			document.removeEventListener("pointerdown", away, true);
		};
	}, []);
	if (!at) return null;
	return (
		<section
			ref={box}
			id={id}
			tabIndex={-1}
			role="dialog"
			aria-label="CPU and memory history"
			class="vt-panel"
			style={{ left: `${at.left}px`, bottom: `${at.bottom}px`, width: `${at.width}px`, height: `${at.height}px` }}
			onKeyDown={(e) => {
				if (e.key !== "Escape" || e.defaultPrevented) return;
				e.preventDefault();
				e.stopPropagation();
				onClose();
			}}
		>
			{children}
		</section>
	);
}

const EVENT_WORDS: Record<VitalsEvent["kind"], (e: VitalsEvent) => string> = {
	oom: (e) => (e.process ? `Out of memory: Linux stopped ${e.process}` : "Out of memory: Linux stopped a program"),
	start: () => "Started",
	stop: () => "Stopped",
	resize: (e) => (e.memory_limit_mib ? `Resized to ${size(e.memory_limit_mib)}` : "Resized"),
};

/** The plots' drawing box; CSS stretches it to the space they get. */
const PW = 600;
const MEM_H = 120;
const CPU_H = 64;

/** What a range shows before anything has come. */
const EMPTY: History = { samples: [], ooms: [], events: [], every_ms: 0, step_ms: 0 };

/** The span a range's peaks cover, in words. */
const SPAN_WORDS: Record<Range, string> = { live: "15 min", "1h": "1 hour", "24h": "24 hours", "7d": "7 days", "30d": "30 days", all: "all time" };

/** The history, inline or in the sheet: the range, its peaks in words, the readout row, memory over CPU, and its events.
 * A range switch keeps everything where it is: the last range's data stays drawn (dimmed) until the new one arrives. */
function HistoryView({ dine, row, live, range, onRange }: { dine: Dine; row: Row; live: History; range: Range; onRange: (r: Range) => void }) {
	const fetched = useRange(dine, row, range);
	const last = useRef<{ range: Range; h: History | "error" | null } | null>(null);
	const view = shown(range, range === "live" ? live : fetched, last.current);
	if (!view.waiting) last.current = view;
	const now = Date.now();
	const policy = row.workspace.policy;
	const g = model(view.h, view.range, now, limitOf(live.samples[live.samples.length - 1], policy.memory_mib), row.workspace.oom?.at_ms);
	return (
		<div class="vt-history">
			<div class="vt-history-bar">
				<Segmented label="Time range" value={range} options={RANGES} onChange={onRange} />
				<Peaks facts={g.facts} range={view.range} />
			</div>
			<Graph g={g} got={view.h} waiting={view.waiting} now={now} cpus={policy.cpus} policyMib={policy.memory_mib} />
		</div>
	);
}

/** The shown range's peaks and kills, in words. */
function Peaks({ facts, range }: { facts: ReturnType<typeof rangeFacts>; range: Range }) {
	const kills = facts.kills === 0 ? "no OOM kills" : facts.kills === 1 ? "1 OOM kill" : `${facts.kills} OOM kills`;
	return (
		<p class="vt-peaks">
			<span>Peak, {SPAN_WORDS[range]}:</span> {facts.memory ? `${facts.memory.used} (${facts.memory.percent}% of ${facts.memory.limit})` : "no readings"}
			{facts.cpu && ` · ${facts.cpu}`}
			{" · "}
			<span class={facts.kills ? "vt-kills" : undefined}>{kills}</span>
		</p>
	);
}

/** What the graph draws for a range's data: its span, top, marks and peaks. */
function model(got: History | "error" | null, range: Range, now: number, limitMib: number, oom?: number) {
	const h = got === null || got === "error" ? EMPTY : got;
	const span = rangeSpan(range, now, h);
	const ooms = [...h.ooms, ...(oom ? [oom] : [])];
	const top = Math.max(limitMib, ...h.samples.map((s) => s.memory_limit_mib ?? 0));
	return { h, span, ooms, top, facts: rangeFacts(h.samples, h.events, ooms, span.from, span.to, limitMib) };
}

/** One plot of the graph: gridlines at its axis's values, the range's marks across it, and a dot on the newest reading. */
function Plot({ kind, height, max, ticks, marks: ms, now, cross, children }: { kind: string; height: number; max: number; ticks: { value: number }[]; marks: Mark[]; now: { x: number; v: number } | null; cross: { f: number; v: number | undefined } | null; children: ComponentChildren }) {
	const y = (v: number) => height - (Math.min(v / max, 1) || 0) * height;
	return (
		<div class={`vt-plot-wrap ${kind}`}>
			<svg class={`vt-plot ${kind}`} viewBox={`0 0 ${PW} ${height}`} preserveAspectRatio="none" aria-hidden="true">
				{ticks.map((t) => (
					<line key={t.value} class="vt-grid" x1={0} x2={PW} y1={y(t.value)} y2={y(t.value)} vector-effect="non-scaling-stroke" />
				))}
				{children}
				{ms.map((m) => (
					<line key={`${m.kind}${m.at}`} class={`vt-mark ${m.kind}`} x1={m.x} x2={m.x} y1={0} y2={height} vector-effect="non-scaling-stroke" />
				))}
			</svg>
			{now && <i class="vt-now" style={{ left: `${(now.x / PW) * 100}%`, top: `${(y(now.v) / height) * 100}%` }} />}
			{cross && <i class="vt-cross" style={{ left: `${cross.f * 100}%` }} />}
			{cross && cross.v !== undefined && <i class="vt-cross-dot" style={{ left: `${cross.f * 100}%`, top: `${(y(cross.v) / height) * 100}%` }} />}
		</div>
	);
}

/** A plot's value labels, beside it. */
function YAxis({ ticks, max }: { ticks: { value: number; label: string }[]; max: number }) {
	return (
		<div class="vt-yaxis" aria-hidden="true">
			{ticks.map((t) => (
				<span key={t.value} style={{ bottom: `${(Math.min(t.value / max, 1) || 0) * 100}%` }}>
					{t.label}
				</span>
			))}
		</div>
	);
}

const clock = (t: number) => new Date(t).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const stamp = (t: number) => new Date(t).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });

/** The row above the charts, Grafana-legend style: the time and the values at the crosshair, or the newest reading
 * when there is none, so nothing is only on hover. Its height never changes. */
function Readout({ at: t, sample, events, latest: isLatest, policyMib }: { at: number | null; sample: Vitals | null; events: Mark[]; latest: boolean; policyMib: number }) {
	const r = readout(sample, policyMib);
	return (
		<p class="vt-readout" aria-live="polite">
			<time>{t === null ? "No readings yet" : isLatest ? `Latest, ${clock(t)}` : stamp(t)}</time>
			<span class={`vt-ro-mem tone-${r.tone}`}>
				<i aria-hidden="true" />
				{r.memory}
			</span>
			{r.cpu && (
				<span class="vt-ro-cpu">
					<i aria-hidden="true" />
					{r.cpu}
				</span>
			)}
			{events.map((m) => (
				<span key={`${m.kind}${m.at}`} class={`vt-ro-event ${m.kind}`}>
					{EVENT_WORDS[m.kind](m.event ?? { at_ms: m.at, kind: m.kind })}, {clock(m.at)}
				</span>
			))}
		</p>
	);
}

/** Events listed beside the graph; more scroll in the list. */
const LISTED = 20;

/** Every part keeps its size whatever the range holds, so a switch or a new reading changes only what is drawn and written. */
function Graph({ g, got, waiting, now, cpus, policyMib }: { g: ReturnType<typeof model>; got: History | "error" | null; waiting: boolean; now: number; cpus: number; policyMib: number }) {
	const { h, span, ooms, top } = g;
	const { from, to } = span;
	// The crosshair's time: kept while new readings arrive, so it holds still under the pointer.
	const [cur, setCur] = useState<number | null>(null);
	const box = { from, to, width: PW, gapMs: joinWithin(h) };
	const mem = spark(h.samples, "memory", top, { ...box, height: MEM_H });
	const lim = spark(h.samples, "limit", top, { ...box, height: MEM_H });
	const cpu = spark(h.samples, "cpu", cpus * 1000, { ...box, height: CPU_H });
	const ms = marks(h.events, ooms, from, to, PW);
	const offset = -new Date(now).getTimezoneOffset() * 60_000;
	// A phone's axis has room for fewer labels.
	const axis = axisTicks(from, to, innerWidth < 560 ? 4 : 6, offset);
	const memTicks = valueTicks(top, "memory", 3);
	const cpuTicks = valueTicks(cpus * 1000, "cpu", 3);
	const summarized = !!h.step_ms;
	const words = [...ms].reverse().slice(0, LISTED);
	const note = got === "error" ? "This machine did not answer with its history. Its dine may be too old to keep it." : span.old ? "This machine keeps only the last 15 minutes, shown here. Longer history needs a newer dine on it." : got === null ? "Loading the history..." : null;
	const frac = (t: number) => (t - from) / Math.max(to - from, 1);
	// Amber and red only where memory passed 85% and 95% of the limit it had then.
	const spans = toneSpans(h.samples, policyMib, box.gapMs);
	const clipId = useRef(`vt-clip-${Math.random().toString(36).slice(2)}`).current;
	// The newest reading gets a dot when it is current: no dot after the sandbox stopped or the machine went quiet.
	const tip = (kind: "memory_mib" | "cpu_milli") => {
		const s = [...h.samples].reverse().find((x) => x[kind] !== undefined);
		return s && to - s.at_ms <= box.gapMs ? { x: PW * frac(s.at_ms), v: s[kind]! } : null;
	};
	const read = cur === null ? null : hover(h.samples, ms, cur, box.gapMs, (to - from) * 0.012);
	const newest = h.samples[h.samples.length - 1] ?? null;
	const cross = (k: "memory_mib" | "cpu_milli") => (cur === null ? null : { f: frac(read?.sample ? read.sample.at_ms : cur), v: read?.sample?.[k] });
	// Mouse hover, and a finger pressed and dragged sideways (an upward or downward drag still scrolls).
	const point = (e: PointerEvent) => {
		const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
		setCur(from + Math.min(Math.max((e.clientX - r.left) / r.width, 0), 1) * (to - from));
	};
	// A finger's reading stays after it lifts, to be read, until a tap elsewhere (the chart then loses focus) or a scroll.
	const track = { onPointerMove: point, onPointerDown: point, onPointerLeave: (e: PointerEvent) => e.pointerType === "mouse" && setCur(null), onPointerCancel: () => setCur(null) };
	const key = (e: KeyboardEvent) => {
		if (e.key === "Escape" && cur !== null) {
			e.stopPropagation();
			return setCur(null);
		}
		const dir = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
		if (!dir && e.key !== "Home" && e.key !== "End") return;
		e.preventDefault();
		const at = e.key === "Home" ? (h.samples[0]?.at_ms ?? null) : e.key === "End" ? (newest?.at_ms ?? null) : stepTo(h.samples, read?.sample?.at_ms ?? cur, dir as -1 | 1);
		setCur(at);
	};
	const memPaths = (
		<>
			{summarized && <path class="vt-band" d={mem.band} />}
			<path class="vt-area" d={mem.area} />
			<path class="vt-limit" d={lim.line} vector-effect="non-scaling-stroke" />
			<path class="vt-line" d={mem.line} vector-effect="non-scaling-stroke" />
		</>
	);
	return (
		<div class={`vt-graph${waiting ? " waiting" : ""}`} aria-busy={waiting ? "true" : undefined}>
			<div class="vt-main">
				{cur === null ? <Readout at={newest?.at_ms ?? null} sample={newest} events={[]} latest policyMib={policyMib} /> : <Readout at={read?.sample?.at_ms ?? cur} sample={read?.sample ?? null} events={read?.events ?? []} latest={false} policyMib={policyMib} />}
				<div class="vt-chart" tabIndex={0} role="group" aria-label="Memory and CPU over time. Left and right arrows step through the readings." onKeyDown={key} onBlur={() => setCur(null)}>
					<div class="vt-plot-head">
						<span>Memory</span>
						<span>{size(top)} limit</span>
					</div>
					<YAxis ticks={memTicks} max={top} />
					<div class="vt-cell-plot" {...track}>
						<Plot kind="mem" height={MEM_H} max={top} ticks={memTicks} marks={ms} now={tip("memory_mib")} cross={cross("memory_mib")}>
							<defs>
								{(["warn", "danger"] as const).map((t) => (
									<clipPath key={t} id={`${clipId}-${t}`}>
										{spans
											.filter((x) => x.tone === t)
											.map((x) => {
												// A lone reading still gets a sliver of its colour.
												const x0 = PW * frac(x.from) - (x.to === x.from ? 1 : 0);
												return <rect key={x.from} x={x0} y={0} width={Math.max(PW * frac(x.to) - x0, 2)} height={MEM_H} />;
											})}
									</clipPath>
								))}
							</defs>
							{memPaths}
							<g class="vt-tone warn" clip-path={`url(#${clipId}-warn)`}>
								<path class="vt-area" d={mem.area} />
								<path class="vt-line" d={mem.line} vector-effect="non-scaling-stroke" />
							</g>
							<g class="vt-tone danger" clip-path={`url(#${clipId}-danger)`}>
								<path class="vt-area" d={mem.area} />
								<path class="vt-line" d={mem.line} vector-effect="non-scaling-stroke" />
							</g>
						</Plot>
						{waiting && <span class="vt-loading" aria-hidden="true" />}
						{note && <p class="vt-plot-note">{note}</p>}
					</div>
					<div class="vt-plot-head">
						<span>CPU</span>
						<span>
							{cpus} {cpus === 1 ? "core" : "cores"}
						</span>
					</div>
					<YAxis ticks={cpuTicks} max={cpus * 1000} />
					<div class="vt-cell-plot" {...track}>
						<Plot kind="cpu" height={CPU_H} max={cpus * 1000} ticks={cpuTicks} marks={ms} now={tip("cpu_milli")} cross={cross("cpu_milli")}>
							{summarized && <path class="vt-band" d={cpu.band} />}
							<path class="vt-area" d={cpu.area} />
							<path class="vt-line" d={cpu.line} vector-effect="non-scaling-stroke" />
						</Plot>
					</div>
					<div class="vt-axis" aria-hidden="true">
						{axis.map((t, i) => (
							<span key={t.at} class={i === 0 && t.at - from < (to - from) * 0.06 ? "first" : i === axis.length - 1 ? "last" : undefined} style={{ left: `${frac(t.at) * 100}%` }}>
								{t.label}
							</span>
						))}
					</div>
				</div>
			</div>
			<div class="vt-side">
				<ul class="vt-legend">
					<li>
						<i class="line" />
						{/* Both words take the same room, so the legend never rewraps. */}
						<span class="vt-swap">
							<span class={summarized ? "vt-off" : undefined}>Use</span>
							<span class={summarized ? undefined : "vt-off"}>Average</span>
						</span>
					</li>
					{/* Kept in place (hidden) for raw readings, so the legend never rewraps. */}
					<li class={summarized ? undefined : "vt-off"}>
						<i class="band" />
						Highest
					</li>
					<li>
						<i class="limit" />
						Memory limit
					</li>
					<li>
						<i class="hot" />
						Over 85%, 95%
					</li>
					<li>
						<i class="oom" />
						OOM kill
					</li>
					<li>
						<i class="event" />
						Start, stop, resize
					</li>
				</ul>
				<ol class="vt-events" aria-label="Events in this range, newest first">
					{words.map((m) => (
						<li key={`${m.kind}${m.at}`} class={m.kind}>
							<time>{when(m.at)}</time>
							<span>{EVENT_WORDS[m.kind](m.event ?? { at_ms: m.at, kind: m.kind })}</span>
						</li>
					))}
					{words.length === 0 && <li class="vt-earlier">No kills, starts, stops or resizes in this range</li>}
					{ms.length > words.length && <li class="vt-earlier">{ms.length - words.length === 1 ? "1 earlier event" : `${ms.length - words.length} earlier events`} in this range</li>}
				</ol>
			</div>
		</div>
	);
}

/** The agents list's cell: memory as a tiny bar against its limit and the number, then CPU in cores. Nothing for a sandbox that is not running. */
export function ListVitals({ usage, workspace }: { usage: HostUsage | null | undefined; workspace: WorkspaceInfo }) {
	const r: Reading = reading(latest(usage, workspace, Date.now()), workspace.policy.memory_mib);
	if (!r.memory && !r.cpu) return <span class="c-vitals vt-none" />;
	const label = [r.memory && `Memory ${r.memory.text.replace(" / ", " of ")}${r.memory.tone === "ok" ? "" : ", near its limit"}`, r.cpu && `CPU ${r.cpu.text}`].filter(Boolean).join(", ");
	return (
		<span class="c-vitals" role="img" aria-label={label}>
			{r.memory && (
				<span class={`vt-cell tone-${r.memory.tone}`}>
					<Meter value={r.memory.fraction} />
					<span class="vt-val vt-wide">{r.memory.text}</span>
					<span class="vt-val vt-narrow">{r.memory.used}</span>
				</span>
			)}
			{r.cpu && <span class="vt-val vt-list-cpu">{r.cpu.text}</span>}
		</span>
	);
}
