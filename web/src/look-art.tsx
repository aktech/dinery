// Each design direction's own pictures (look.tsx): what an empty page, the empty chat or the sign-in shows beside its
// words. Live chips (2): real dine moments as small floating cards, built from the app's own parts.

import { useEffect, useRef, useState } from "preact/hooks";
import { useLook } from "./look";
import { Glyph, Icon, KindTile, OsMark } from "./ui";
import type { Dine } from "./dine";
import { agentRows, bucketOf, type Row } from "./model";
import { isShell } from "./shells";
import { bays, tally, type Bay, type Cell } from "./look-bays";
import type { Bucket } from "./route";

const UBUNTU = { id: "ubuntu", like: ["debian"], name: "Ubuntu 24.04.1 LTS", version: "24.04", arch: "x86_64" };

/** The agent's minutes tick once, a while after the chips arrive: a change, never a loop. */
function useTickOnce(from: number, after: number) {
	const [n, set] = useState(from);
	useEffect(() => {
		const t = setTimeout(() => set(from + 1), after);
		return () => clearTimeout(t);
	}, []);
	return n;
}

/** Four moments from a day with dine, as the app draws them: an agent at work, a call let out, a secret swapped on
 * the way out, a machine and its sandboxes. */
export function LiveChips({ machine = "workstation", where }: { machine?: string; where: string }) {
	const mins = useTickOnce(2, 5200);
	return (
		<div class={`live-chips live-${where}`} aria-hidden="true">
			<div class="live-chip lc-agent">
				<KindTile brand="claude" />
				<span class="lc-main">
					<span class="lc-title">Fix the flaky checkout test</span>
					<span class="lc-sub">claude on {machine}</span>
				</span>
				<span class="lc-state working">
					<Glyph tone="working" />
					Working
				</span>
				<span class="lc-time">
					<b key={mins} class={mins > 2 ? "m-num" : undefined}>
						{mins}m
					</b>
				</span>
			</div>
			<div class="live-chip lc-net">
				<span class="lc-icon">{Icon.globe({ size: 18 })}</span>
				<span class="lc-main">
					<span class="lc-title">api.github.com</span>
					<span class="lc-sub">GET /repos/acme/web/pulls</span>
				</span>
				<span class="lc-state allowed">
					{Icon.check({ size: 15 })}
					Allowed
				</span>
			</div>
			<div class="live-chip lc-secret">
				<span class="lc-icon">{Icon.key({ size: 18 })}</span>
				<span class="lc-main">
					<span class="lc-title">
						<code>GITHUB_TOKEN</code>
					</span>
					<span class="lc-sub">Swapped in on the way out</span>
				</span>
			</div>
			<div class="live-chip lc-machine">
				<span class="lc-icon lc-os">
					<OsMark os={UBUNTU} size={18} />
				</span>
				<span class="lc-main">
					<span class="lc-title">{machine}</span>
					<span class="lc-sub">3 sandboxes</span>
				</span>
				<span class="lc-online">Online</span>
			</div>
		</div>
	);
}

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
function Tally({ cells }: { cells: Cell[] }) {
	return (
		<ul class="field-tally">
			{tally(cells)
				.filter(([, n]) => n > 0)
				.map(([b, n]) => (
					<li key={b} class={`t-${b}`}>
						<svg viewBox={`0 0 ${SW} ${SH}`} width="11" height="22" aria-hidden="true">
							<Slab x={0} y={0} b={b} />
						</svg>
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
	return null;
}

/** The chat's head in a direction: the orchestrator's machine and the sandboxes on it. */
export function LookChatHead({ dine, machine }: { dine: Dine; machine: { id: string; name: string } }) {
	const look = useLook();
	if (look !== 1) return null;
	const f = fleet(dine);
	const bay = f.bays.find((b) => b.id === machine.id) ?? { id: machine.id, name: machine.name, cells: [] };
	return (
		<header class="field-chat">
			<div class="field-chat-words">
				<h1>{machine.name}</h1>
				<p>
					Your orchestrator runs here, beside {bay.cells.length} {bay.cells.length === 1 ? "agent" : "agents"}.
				</p>
			</div>
			<ChatShelf bay={bay} />
		</header>
	);
}

function ChatShelf({ bay }: { bay: Bay }) {
	const lit = useLit(bay.cells);
	return <Shelf bay={bay} lit={lit} from={0} />;
}

/** What a direction shows beside an empty page's words or the sign-in's steps. */
export function LookArt({ where, machine }: { where: "empty" | "signin"; machine?: string }) {
	const look = useLook();
	if (look === 1 && where === "signin")
		return (
			<aside class="field-signin" aria-hidden="true">
				<p class="field-signin-to">Signing in to</p>
				<p class="field-signin-name" style={{ "--n": (machine ?? "your machine").length }}>
					{machine ?? "your machine"}
				</p>
				<OpenSandbox />
			</aside>
		);
	if (look === 2) return <LiveChips where={where} machine={machine} />;
	return null;
}

/** The empty chat's picture. */
export function LookDesk() {
	const look = useLook();
	if (look === 2) return <LiveChips where="chat" />;
	return null;
}
