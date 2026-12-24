// The side panel's Network tab: every call the sandbox made out through its
// machine's egress proxy in the last day, newest first, or the same day
// counted by host.

import { useEffect, useState } from "preact/hooks";
import { ago, sentence } from "./changes-view";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { hostRows, netRows, netSummary } from "./net-view";
import { Segmented } from "./segmented";
import type { NetPart } from "./types";
import "./audit.css";

type View = "calls" | "blocked" | "hosts";
const DAY_MS = 86_400_000;
const LIMIT = 500;

export function NetPane({ dine, row }: { dine: Dine; row: Row }) {
	const [view, setView] = useState<View>("calls");
	const [parts, setParts] = useState<NetPart[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const ws = row.workspace.id;
	useEffect(() => {
		let live = true;
		setParts(null);
		const load = () =>
			dine
				.request(row.machine, { op: "net_audit", query: { sandbox: ws, since_ms: Date.now() - DAY_MS, limit: LIMIT, blocked_only: view === "blocked" }, summary: view === "hosts", fleet: false })
				.then((r) => {
					if (r.result !== "net_audit") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
					if (live) (setParts(r.parts), setError(null));
				})
				.catch((e) => live && setError(e instanceof Error ? e.message : String(e)));
		void load();
		const t = setInterval(() => document.visibilityState === "visible" && void load(), 5000);
		return () => {
			live = false;
			clearInterval(t);
		};
	}, [ws, row.machine.id, view]);

	const views = (
		<Segmented<View>
			label="What to show"
			class="net-views"
			value={view}
			onChange={setView}
			options={[
				{ value: "calls", label: "All calls" },
				{ value: "blocked", label: "Blocked only" },
				{ value: "hosts", label: "By host" },
			]}
		/>
	);
	let body;
	if (error && !parts) body = <p class="pane-note error-text" role="alert">{sentence(error)}</p>;
	else if (!parts) body = <p class="pane-note">Reading the network log…</p>;
	else body = view === "hosts" ? <ByHost parts={parts} machine={row.machine.name} /> : <Calls parts={parts} view={view} machine={row.machine.name} />;
	return (
		<div class="audit-pane net-pane">
			{views}
			{body}
			{parts && error && <p class="pane-note">Could not refresh. {sentence(error)}</p>}
			{parts?.filter((p) => p.error).map((p) => <p key={p.machine} class="pane-note error-text">{p.machine} did not answer. {sentence(p.error!)}</p>)}
		</div>
	);
}

const empty = (machine: string) => <p class="pane-note">No network calls logged yet. Calls this sandbox makes leave through {machine}'s egress proxy and show here.</p>;

function Lost({ parts }: { parts: NetPart[] }) {
	const { lost } = netSummary(parts);
	return lost ? <span class="audit-refused">{lost}</span> : null;
}

function Calls({ parts, view, machine }: { parts: NetPart[]; view: View; machine: string }) {
	const rows = netRows(parts);
	const sum = netSummary(parts);
	if (rows.length === 0) return view === "blocked" ? <p class="pane-note">Nothing was blocked in the last day.</p> : empty(machine);
	return (
		<>
			<p class="pane-sum net-sum">
				<span>{view === "blocked" ? `${rows.length} blocked in the last day` : sum.calls}</span>
				{view === "calls" && sum.blocked && <span class="audit-refused">{sum.blocked}</span>}
				<Lost parts={parts} />
			</p>
			<div class="net-head" aria-hidden="true">
				<span>When</span>
				<span>Kind</span>
				<span>Host</span>
				<span>Address</span>
			</div>
			<ul class="net-list">
				{rows.map(({ at_ms, line }, i) => (
					<li key={`${at_ms}-${i}`} class={line.blocked ? "is-refused" : ""}>
						<span class="net-time" title={new Date(at_ms).toLocaleString()}>{ago(at_ms / 1000)}</span>
						<span class="net-kind">{line.kind}</span>
						<span class={`net-host${line.host ? "" : " none"}`} title={line.host}>{line.host || "no name"}</span>
						<span class="net-dest mono">{line.dest}</span>
						<span class="net-detail" title={line.detail}>{line.detail}</span>
					</li>
				))}
			</ul>
			{parts.some((p) => p.more) && <p class="pane-note">Showing the newest {LIMIT}.</p>}
		</>
	);
}

function ByHost({ parts, machine }: { parts: NetPart[]; machine: string }) {
	const rows = hostRows(parts);
	if (rows.length === 0) return empty(machine);
	return (
		<>
			<p class="pane-sum net-sum">
				<span>
					{rows.length} {rows.length === 1 ? "host" : "hosts"} in the last day
				</span>
				<Lost parts={parts} />
			</p>
			<div class="net-by-host scroll" role="region" aria-label="Calls by host">
				<table>
					<thead>
						<tr>
							<th>Host</th>
							<th title="HTTP requests dine read">Requests</th>
							<th title="Connections and UDP flows">Conns</th>
							<th title="DNS questions">DNS</th>
							<th>Blocked</th>
							<th title="Bytes up and down">Data</th>
						</tr>
					</thead>
					<tbody>
						{rows.map((h) => (
							<tr key={h.host} class={h.blocked ? "is-refused" : ""}>
								<td class="net-host" title={h.host}>
									{h.host || "no name"}
									{h.credentials && <small>{h.credentials}</small>}
								</td>
								<td>{h.requests}</td>
								<td>{h.conns}</td>
								<td>{h.dns}</td>
								<td class="net-blocked">{h.blocked}</td>
								<td>{h.bytes}</td>
							</tr>
						))}
					</tbody>
				</table>
			</div>
		</>
	);
}
