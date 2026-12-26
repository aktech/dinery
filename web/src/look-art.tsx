// Each design direction's own pictures (look.tsx): what an empty page, the empty chat or the sign-in shows beside its
// words, built from the real fleet.

import { useEffect, useRef, useState } from "preact/hooks";
import { MachineRoom } from "./look-iso";
import { Glyph, Icon, KindTile, OsMark, type Tone } from "./ui";
import { useLook } from "./look";
import type { Dine, MachineState } from "./dine";
import { agentRows, bucketOf, type Row } from "./model";
import { isShell } from "./shells";
import { bays, fitCells, tally, type Bay, type Cell } from "./look-bays";
import type { Bucket } from "./route";

// ---------- 1: Ember field ----------
// A sandbox is drawn as the logo's own slab (22 by 44, radius 4): a tall block standing on its machine's shelf. Its
// fill says its state: lit paper while it works, deep teal with a raised mark when it needs you, hollow when idle,
// a dashed outline when stopped.

const SW = 22;
const SH = 44;
const GAP = 8;

const WORD: Record<Bucket, [string, string]> = {
	needs: ["needs you", "need you"],
	working: ["working", "working"],
	idle: ["idle", "idle"],
	stopped: ["stopped", "stopped"],
};

/** The agents the list counts (shells are not agents), each with its machine and state. */
function fleet(dine: Dine) {
	const rows = agentRows(dine).filter((r: Row) => !isShell(r.agent.harness));
	const items = rows.map((r) => ({ key: r.machine.id + r.agent.id, machine: r.machine, b: bucketOf(r) }));
	return { items, bays: bays(items, [...dine.states.values()].map((m) => m.machine)) };
}

/** The keys of sandboxes that started working since the last draw: they light once, never again until they stop. */
function useLit(cells: Cell[]) {
	const prev = useRef<Map<string, Bucket> | null>(null);
	const lit = new Set<string>();
	if (prev.current) for (const c of cells) if (c.b === "working" && prev.current.get(c.key) !== "working") lit.add(c.key);
	useEffect(() => {
		prev.current = new Map(cells.map((c) => [c.key, c.b]));
	});
	return lit;
}

function Slab({ x, y, b, lit, i = 0 }: { x: number; y: number; b: Bucket; lit?: boolean; i?: number }) {
	return (
		<g class={`slab s-${b}${lit ? " lit-now" : ""}`} transform={`translate(${x} ${y})`} style={{ "--i": i }}>
			<rect class="slab-body" x="1" y="1" width={SW - 2} height={SH - 2} rx="4" />
			{b === "working" && <rect class="slab-mark" x="6" y={SH - 11} width={SW - 12} height="3" rx="1.5" />}
			{b === "needs" && (
				<>
					<rect class="slab-mark" x={SW / 2 - 1.5} y="10" width="3" height="14" rx="1.5" />
					<rect class="slab-mark" x={SW / 2 - 1.5} y="28" width="3" height="3" rx="1.5" />
				</>
			)}
		</g>
	);
}

/** One machine: its sandboxes standing on a shelf, its name and count under it. */
function Shelf({ bay, lit, from }: { bay: Bay; lit: Set<string>; from: number }) {
	const n = Math.max(bay.cells.length, 1);
	const w = n * SW + (n - 1) * GAP + 12;
	return (
		<figure class="shelf">
			<svg viewBox={`0 0 ${w} ${SH + 10}`} width={w} height={SH + 10} aria-hidden="true">
				{bay.cells.length === 0 && <rect class="slab-ghost" x="7" y="1" width={SW - 2} height={SH - 2} rx="4" />}
				{bay.cells.map((c, i) => (
					<Slab key={c.key} x={6 + i * (SW + GAP)} y={0} b={c.b} lit={lit.has(c.key)} i={from + i} />
				))}
				<rect class="shelf-base" x="0" y={SH + 3} width={w} height="5" rx="2.5" />
			</svg>
			<figcaption>
				<b>{bay.name}</b> {bay.cells.length}
			</figcaption>
		</figure>
	);
}

/** The counts under the headline, each beside its own small slab. */
function Tally({ cells, cube }: { cells: Cell[]; cube?: boolean }) {
	return (
		<ul class="field-tally">
			{tally(cells)
				.filter(([, n]) => n > 0)
				.map(([b, n]) => (
					<li key={b} class={`t-${b}`}>
						{cube ? (
							<i class={`tally-cube c-${b}`} aria-hidden="true" />
						) : (
							<svg viewBox={`0 0 ${SW} ${SH}`} width="11" height="22" aria-hidden="true">
								<Slab x={0} y={0} b={b} />
							</svg>
						)}
						<b>{n}</b> {WORD[b][n === 1 ? 0 : 1]}
					</li>
				))}
		</ul>
	);
}

/** An empty sandbox, its door swung open, waiting on its machine's shelf. */
function OpenSandbox({ machine }: { machine?: string }) {
	return (
		<figure class="open-box">
			<svg viewBox="0 0 132 170" width="132" height="170" aria-hidden="true">
				<rect class="slab-body" x="2" y="2" width="76" height="152" rx="12" />
				<rect class="open-inside" x="14" y="14" width="52" height="128" rx="5" />
				<path class="open-door" d="M66 14 L104 4 V152 L66 142 Z" />
				<rect class="slab-mark" x="94" y="72" width="4" height="16" rx="2" />
				<rect class="shelf-base" x="0" y="161" width="132" height="7" rx="3.5" />
			</svg>
			{machine && (
				<figcaption>
					<b>{machine}</b> 0
				</figcaption>
			)}
		</figure>
	);
}

/** The agents page's field: every machine's shelf, one sandbox per agent, lit by its state. */
function FieldShelves({ dine, empty }: { dine: Dine; empty: boolean }) {
	const f = fleet(dine);
	const lit = useLit(f.items);
	if (empty) return <OpenSandbox machine={f.bays.length === 1 ? f.bays[0].name : undefined} />;
	let from = 0;
	return (
		<div class="field-art">
			<Tally cells={f.items} />
			<div class="shelves">
				{f.bays.map((bay) => {
					const s = <Shelf key={bay.id} bay={bay} lit={lit} from={from} />;
					from += bay.cells.length;
					return s;
				})}
			</div>
		</div>
	);
}

/** The picture a direction sets in the agents page's head, built from the real list. */
export function LookHero({ dine, empty }: { dine: Dine; empty: boolean }) {
	const look = useLook();
	if (look === 1) return <FieldShelves dine={dine} empty={empty} />;
	if (look === 2) return <Room dine={dine} empty={empty} />;
	if (look === 3) return empty ? <Moments machine={[...dine.states.values()][0]?.machine.name ?? "workstation"} /> : <Tally cells={fleet(dine).items} cube />;
	if (look === 4 && !empty) return <Desk dine={dine} />;
	return null;
}

// ---------- 4: Tactile ----------
// Calm ink on paper. The counts are white cards with one big figure each; the machines are the one module set on a
// warm ink panel, each agent a small cell: paper while it works, teal when it needs you, hollow when idle.

const STATE: Record<Bucket, [string, Tone]> = {
	needs: ["Needs you", "needs"],
	working: ["Working", "working"],
	idle: ["Idle", "idle"],
	stopped: ["Stopped", "done"],
};

function Desk({ dine }: { dine: Dine }) {
	const f = fleet(dine);
	return (
		<div class="tx-desk">
			<ul class="tx-stats">
				{tally(f.items).map(([b, n]) => (
					<li key={b} class={`tx-stat t-${b}`}>
						<span class="tx-label">
							<Glyph tone={STATE[b][1]} />
							{STATE[b][0]}
						</span>
						<span class="tx-fig">
							<b>{n}</b>
							<span>of {f.items.length}</span>
						</span>
					</li>
				))}
			</ul>
			<Machines states={[...dine.states.values()]} bays={f.bays} />
		</div>
	);
}

/** A machine's agents as cells on one line, as many as its room holds, the rest counted. */
function Cells({ cells }: { cells: Cell[] }) {
	const ref = useRef<HTMLSpanElement>(null);
	const [width, setWidth] = useState(0);
	useEffect(() => {
		const el = ref.current;
		if (!el) return;
		// Its content box: the padding keeps a ringed cell's outline inside the clip.
		const ro = new ResizeObserver(() => setWidth(el.clientWidth - 6));
		ro.observe(el);
		return () => ro.disconnect();
	}, []);
	const f = fitCells(cells, width || Infinity);
	return (
		<span class="tx-cells" ref={ref} aria-hidden="true">
			{f.shown.map((c) => (
				<i key={c.key} class={`c-${c.b}`} />
			))}
			{f.more > 0 && <b class="tx-more">+{f.more}</b>}
		</span>
	);
}

const GB = (mib: number) => `${(mib / 1024).toFixed(mib < 10240 ? 1 : 0)} GB`;

/** The machines on warm ink: each one's name, whether it answers, and its agents as cells (or, with none yet, its memory). */
function Machines({ states, bays: list }: { states: MachineState[]; bays: Bay[] }) {
	const online = states.filter((m) => m.link === "online").length;
	return (
		<section class="tx-panel" aria-label="Machines">
			<header class="tx-panel-head">
				<span class="tx-panel-title">
					{Icon.server({ size: 16 })}
					Machines
				</span>
				<span class={online ? "tx-live" : "tx-live off"}>
					<i aria-hidden="true" />
					{online} of {states.length} online
				</span>
			</header>
			<ul class="tx-machines">
				{list.map((bay) => {
					const m = states.find((s) => s.machine.id === bay.id);
					const mem = m?.usage?.memory;
					return (
						<li key={bay.id}>
							<span class="tx-m-name">
								<OsMark os={m?.os} size={16} />
								<span>{bay.name}</span>
							</span>
							{bay.cells.length > 0 ? (
								<Cells cells={bay.cells} />
							) : mem ? (
								<span class="tx-mem">
									<span class="tx-bar" aria-hidden="true">
										<i style={{ width: `${Math.min(100, (mem.used_mib / mem.host_total_mib) * 100)}%` }} />
									</span>
									{GB(mem.used_mib)} of {GB(mem.host_total_mib)}
								</span>
							) : (
								<span class="tx-cells" />
							)}
							<b class="tx-m-count">
								{bay.cells.length} <span>{bay.cells.length === 1 ? "agent" : "agents"}</span>
							</b>
						</li>
					);
				})}
			</ul>
		</section>
	);
}

// ---------- 3: Poster ----------

const UBUNTU = { id: "ubuntu", like: ["debian"], name: "Ubuntu 24.04.1 LTS", version: "24.04", arch: "x86_64" };

/** Four moments from a day with dine, as the app draws them, set in a strict grid: an agent at work, a call let out,
 * a secret swapped on the way out, a machine and its sandboxes. */
function Moments({ machine }: { machine: string }) {
	return (
		<div class="moments" aria-hidden="true">
			<article class="mo mo-agent">
				<KindTile brand="claude" />
				<span class="mo-main">
					<b>Fix the flaky checkout test</b>
					<span>claude on {machine}</span>
				</span>
				<span class="mo-state">
					<Glyph tone="working" />
					Working
				</span>
			</article>
			<article class="mo">
				<span class="mo-icon">{Icon.globe({ size: 20 })}</span>
				<span class="mo-main">
					<b>api.github.com</b>
					<span>GET /repos/acme/web/pulls</span>
				</span>
				<span class="mo-state mo-ok">
					{Icon.check({ size: 16 })}
					Allowed
				</span>
			</article>
			<article class="mo">
				<span class="mo-icon">{Icon.key({ size: 20 })}</span>
				<span class="mo-main">
					<b>
						<code>GITHUB_TOKEN</code>
					</b>
					<span>Swapped in on the way out</span>
				</span>
			</article>
			<article class="mo mo-machine">
				<span class="mo-icon">
					<OsMark os={UBUNTU} size={20} />
				</span>
				<span class="mo-main">
					<b>{machine}</b>
					<span>3 sandboxes</span>
				</span>
				<span class="mo-state mo-ok">Online</span>
			</article>
		</div>
	);
}

// ---------- 2: Machine room ----------

/** The room under the headline: the counts, the machines, and on a phone their names (the drawing is too small for them). */
function Room({ dine, empty }: { dine: Dine; empty: boolean }) {
	const f = fleet(dine);
	const lit = useLit(f.items);
	return (
		<div class={empty ? "room room-empty" : "room"}>
			{!empty && <Tally cells={f.items} cube />}
			<MachineRoom bays={f.bays} lit={lit} open={empty} big={empty} />
			<p class="room-names">
				{f.bays.map((b) => (
					<span key={b.id}>
						<b>{b.name}</b> {b.cells.length}
					</span>
				))}
			</p>
		</div>
	);
}

/** The chat's head in a direction: the orchestrator's machine and the sandboxes on it. */
export function LookChatHead({ dine, machine }: { dine: Dine; machine: { id: string; name: string } }) {
	const look = useLook();
	if (look === 4) return null;
	if (look === 3)
		return (
			<header class="poster-chat">
				<h1>{machine.name}</h1>
			</header>
		);
	if (look !== 1 && look !== 2) return null;
	const f = fleet(dine);
	const bay = f.bays.find((b) => b.id === machine.id) ?? { id: machine.id, name: machine.name, cells: [] };
	return (
		<header class={look === 1 ? "field-chat" : "field-chat room-chat"}>
			<div class="field-chat-words">
				<h1>{machine.name}</h1>
				<p>
					Your orchestrator runs here, beside {bay.cells.length} {bay.cells.length === 1 ? "agent" : "agents"}.
				</p>
			</div>
			{look === 1 ? <ChatShelf bay={bay} /> : <ChatRoom bay={bay} />}
		</header>
	);
}

function ChatRoom({ bay }: { bay: Bay }) {
	const lit = useLit(bay.cells);
	return <MachineRoom bays={[{ ...bay, name: "" }]} lit={lit} />;
}

function ChatShelf({ bay }: { bay: Bay }) {
	const lit = useLit(bay.cells);
	return <Shelf bay={bay} lit={lit} from={0} />;
}

/** What a direction shows beside the sign-in's steps. */
export function LookArt({ where, machine, machines }: { where: "empty" | "signin"; machine?: string; machines?: MachineState[] }) {
	const look = useLook();
	if (look === 4 && where === "empty" && machines?.length)
		return <Machines states={machines} bays={machines.map((m) => ({ id: m.machine.id, name: m.machine.name, cells: [] }))} />;
	if (where !== "signin") return null;
	const name = machine ?? "your machine";
	if (look === 4)
		return (
			<aside class="tx-signin" aria-hidden="true">
				<p class="tx-signin-to">Signing in to</p>
				<p class="tx-signin-name">{name}</p>
				<div class="tx-panel">
					<Moments machine={name} />
				</div>
			</aside>
		);
	if (look === 3)
		return (
			<aside class="field-signin poster-signin" aria-hidden="true">
				<p class="field-signin-name" style={{ "--n": name.length }}>
					{name}
				</p>
				<Moments machine={name} />
			</aside>
		);
	return (
		<aside class={look === 1 ? "field-signin" : "field-signin room-signin"} aria-hidden="true">
			<p class="field-signin-to">Signing in to</p>
			<p class="field-signin-name" style={{ "--n": name.length }}>
				{name}
			</p>
			{look === 1 ? <OpenSandbox /> : <MachineRoom bays={[{ id: "m", name: "", cells: [] }]} lit={new Set()} open big />}
		</aside>
	);
}

/** The empty chat's picture: none in these directions (the chat's head draws its machine). */
export function LookDesk() {
	return null;
}
