// A host's resource use: two mini meters in the sidebar and a section on
// the host page, both live from the machine's watch stream.

import "./usage.css";
import { Meter } from "./meter";
import type { MachineState } from "./dine";
import { cards, glance, sandboxRows, watchdogView, type Meter as Reading } from "./usage-view.ts";

/** Memory over CPU, two thin bars; the exact numbers are in the tooltip. Nothing from a machine too old to send them. */
export function HostMeter({ m }: { m: MachineState }) {
	if (!m.usage || m.link !== "online") return null;
	const g = glance(m.usage);
	return (
		<span class="host-use lbl" title={g.title} role="img" aria-label={g.title.replaceAll("\n", ". ")}>
			<Meter value={g.memory} />
			<Meter value={g.cpu} />
		</span>
	);
}

function Cell({ m }: { m: Reading | null }) {
	if (!m) return <span class="use-cell empty" />;
	return (
		<span class="use-cell">
			<span class="use-cell-text">{m.text}</span>
			<Meter value={m.fraction} />
		</span>
	);
}

/** The host page's usage: memory, CPU and disk, then each sandbox: the heaviest held first where the machine says what each holds, else the busiest. */
export function HostUsagePanel({ m }: { m: MachineState }) {
	const u = m.usage;
	if (!u || m.link !== "online") return null;
	const rows = sandboxRows(u, m.workspaces);
	const wd = watchdogView(u, Date.now());
	return (
		<section class="host-usage" aria-label={`${m.machine.name} resource use`}>
			<div class="use-cards">
				{cards(u).map((c) => (
					<div key={c.key} class="use-card">
						<p class="use-title">{c.title}</p>
						<p class="use-value" title={c.hover}>
							<b>{c.value}</b> {c.of}
						</p>
						<Meter value={c.fraction} />
						{c.warning && (
							<p class={`use-line use-warning ${c.tone}`} role="status">
								{c.warning}
							</p>
						)}
						{c.lines.map((l) => (
							<p key={l} class="use-line">
								{l}
							</p>
						))}
						{c.promised && (
							<div class="use-promised">
								<p class="use-line">{c.promised.text}</p>
								<Meter value={c.promised.fraction} kind={c.promised.over ? "over" : "promised"} />
							</div>
						)}
					</div>
				))}
			</div>
			{wd && (
				<div class="use-card use-watchdog" aria-label="Watchdog">
					<p class="use-title">{wd.title}</p>
					{wd.lines.map((l) => (
						<p key={l} class="use-line">
							{l}
						</p>
					))}
					{wd.problems.map((p) => (
						<p key={p} class="use-line error-text">
							{p}
						</p>
					))}
				</div>
			)}
			{rows.length > 0 && (
				<div class="use-table" role="table" aria-label="Sandboxes by use">
					<div class="use-row use-head" role="row">
						<span role="columnheader">Sandbox</span>
						<span role="columnheader">Size</span>
						<span role="columnheader">{rows.some((r) => r.held) ? "Memory used" : "Memory"}</span>
						<span role="columnheader">CPU</span>
					</div>
					{rows.map((r) => (
						<div key={r.id} class="use-row" role="row">
							<span class="use-name" role="cell">
								{r.name}
							</span>
							<span class="use-size" role="cell">
								{r.state ? `${r.state}, ${r.held}` : r.size}
							</span>
							{r.note ? (
								<span class="use-note" role="cell">
									{r.note}
								</span>
							) : (
								<>
									<span role="cell">
										<Cell m={r.memory} />
									</span>
									<span role="cell">
										<Cell m={r.cpu} />
									</span>
								</>
							)}
						</div>
					))}
				</div>
			)}
		</section>
	);
}
