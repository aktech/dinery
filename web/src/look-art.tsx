// Tactile's pictures (look.css): the agents page's counts and machines, and what an empty page and the sign-in show
// beside their words, built from the real fleet.

import { useEffect, useRef, useState } from "preact/hooks";
import { Glyph, Icon, KindTile, OsMark, type Tone } from "./ui";
import type { Dine, MachineState } from "./dine";
import { agentRows, bucketOf, type Row } from "./model";
import { isShell } from "./shells";
import { bays, fitCells, tally, type Bay, type Cell } from "./look-bays";
import type { Bucket } from "./route";

/** The agents the list counts (shells are not agents), each with its machine and state. */
function fleet(dine: Dine) {
	const rows = agentRows(dine).filter((r: Row) => !isShell(r.agent.harness));
	const items = rows.map((r) => ({ key: r.machine.id + r.agent.id, machine: r.machine, b: bucketOf(r) }));
	return { items, bays: bays(items, [...dine.states.values()].map((m) => m.machine)) };
}

/** The picture in the agents page's head, built from the real list: none while the fleet has no agents. */
export function LookHero({ dine, empty }: { dine: Dine; empty: boolean }) {
	return empty ? null : <Desk dine={dine} />;
}

// The counts are white cards with one big figure each; the machines are the one module set on a warm ink panel, each
// agent a small cell: paper while it works, teal when it needs you, hollow when idle.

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

// The sign-in's moments.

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

/** What the empty agents page shows beside its words (the machines), and the sign-in beside its steps. */
export function LookArt({ where, machine, machines }: { where: "empty" | "signin"; machine?: string; machines?: MachineState[] }) {
	if (where === "empty")
		return machines?.length ? <Machines states={machines} bays={machines.map((m) => ({ id: m.machine.id, name: m.machine.name, cells: [] }))} /> : null;
	const name = machine ?? "your machine";
	return (
		<aside class="tx-signin" aria-hidden="true">
			<p class="tx-signin-to">Signing in to</p>
			<p class="tx-signin-name">{name}</p>
			<div class="tx-panel">
				<Moments machine={name} />
			</div>
		</aside>
	);
}
